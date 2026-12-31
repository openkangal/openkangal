// SPDX-License-Identifier: AGPL-3.0-or-later
//! The value bar: the values of the running sketch tool (H, V, length, angle,
//! radius, ...) as input fields in the tool's settings window
//! (`tool_settings.rs`), below its options: everything of a tool is in one
//! place, and there is no strip of its own under the ribbon.
//!
//! The fields come from `Session::live_fields`; the bar only draws them and
//! reports what the user typed (`Session::set_live`). It follows the cursor
//! live; leaving an edited field locks the typed value, an emptied field
//! releases it. Typed values stay locked until Enter or Esc, as in a
//! sketch tools row: Tab, Shift+Tab or a click on another field only lock and
//! move on (`Session::set_live_held`); Enter places the point from the locked
//! values. A field that takes the keyboard has its whole text selected, so
//! typing replaces it. It knows nothing about any tool.

use super::App;
use crate::icons::accent;
use eframe::egui::{self, Id, Key, Rect, RichText, TextEdit};
use kangal_core::command::{FieldValue, LiveField};
use kangal_core::units::{NumberFormat, Quantity};

const FIELD_WIDTH: f32 = 62.0;
/// The narrowest column of names: the window keeps its width when a step of
/// the tool asks for other values.
const NAME_WIDTH: f32 = 72.0;
/// Put before the original text of a field the user typed into: an edited
/// field never equals its original, even when the typing ends in the text
/// it showed.
const EDITED: char = '\u{0}';

/// Layout memory of the bar (presentation only).
pub(super) struct ValueBar {
    /// Where the bar was last frame (empty when it is not shown).
    pub rect: Rect,
    /// Where the specification tree is, if it is shown.
    #[cfg_attr(not(test), allow(dead_code))]
    pub tree: Option<Rect>,
}

impl Default for ValueBar {
    fn default() -> Self {
        ValueBar {
            rect: Rect::NOTHING,
            tree: None,
        }
    }
}

/// A value typed into a field, on its way to the session.
struct Commit {
    key: &'static str,
    /// `None`: the field was emptied.
    value: Option<FieldValue>,
    /// The field was left some other way than with Enter: lock only
    /// (`Session::set_live_held`).
    hold: bool,
    /// What was typed, if anything: the session tells when it can be read in
    /// two ways.
    typed: Option<String>,
}

fn field_id(key: &str) -> Id {
    Id::unique(("value_field", key))
}

/// The text a field shows: the value in the display units and decimals of
/// the one number formatter (units.rs).
fn shown(field: &LiveField, f: &NumberFormat) -> String {
    match field.value {
        FieldValue::Angle(radians) => f.number(Quantity::Angle, radians),
        FieldValue::Length(v) => f.number(Quantity::Length, v),
        FieldValue::Number(v) => f.number(Quantity::Real, v),
        _ => String::new(),
    }
}

/// What typed `text` means for `field`: `Some(None)` releases the lock,
/// `Some(Some(v))` locks `v`, `None` is not a value. A number is in the
/// display units; a unit may be written (`2 in`, `30deg`); a formula may name
/// parameters (`W / 4`), read at their values now.
fn parse(
    doc: &kangal_core::doc::Document,
    text: &str,
    field: &LiveField,
    f: &NumberFormat,
) -> Option<Option<FieldValue>> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Some(None);
    }
    let kind = kangal_core::params::ParamKind::of_field(&field.value)?;
    let v = match f.parse(kind, trimmed) {
        Ok(v) => v,
        Err(_) => {
            let plain = f.style.plain_numbers(trimmed);
            doc.typed_value(kind, &plain, f.bare()).ok()?
        }
    };
    Some(Some(match field.value {
        FieldValue::Angle(_) => FieldValue::Angle(v),
        _ => FieldValue::Length(v),
    }))
}

/// Marks field `key` to have its whole text selected the next time it is
/// drawn with the keyboard (`select_on_focus`).
fn select_mark(key: &str) -> Id {
    Id::unique(("value_field_select", key))
}

/// Gives field `f` the keyboard with its value selected, so what is typed next
/// replaces it. The selection is made when the field is drawn with the
/// keyboard, over the text it shows then: the value under the mouse may have
/// changed since, and egui reports no `gained_focus` for a focus asked for
/// after the field was drawn.
fn focus_selecting(ctx: &egui::Context, f: &LiveField) {
    let id = field_id(f.key);
    ctx.data_mut(|d| d.insert_temp(select_mark(f.key), true));
    ctx.memory_mut(|m| m.request_focus(id));
}

/// Selects all of `text` in the field `id`, so what is typed next replaces it.
fn select_all(ctx: &egui::Context, id: Id, text: &str) {
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(text.chars().count()),
        )));
    TextEdit::store_state(ctx, id, state);
}

impl App {
    /// Typing a number while a sketch tool runs and nothing else has the
    /// keyboard goes into its first field (call before the widgets are drawn).
    pub(super) fn start_typing(&mut self, ctx: &egui::Context) {
        let Some(first) = self.session.live_fields().first().copied() else {
            return;
        };
        let numeric = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(e, egui::Event::Text(t)
                    if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || "-+.,".contains(c)))
            })
        });
        if numeric {
            focus_selecting(ctx, &first);
        }
    }

    /// Tab came with the keyboard nowhere while a tool runs: into the first
    /// field of the bar, or into the last one (`back`).
    pub(super) fn tab_into_bar(&mut self, ctx: &egui::Context, back: bool) {
        let fields = self.session.live_fields();
        if let Some(f) = if back { fields.last() } else { fields.first() } {
            focus_selecting(ctx, f);
        }
    }

    /// Draws the fields of the running command as rows (name, value), and
    /// passes on what the user typed.
    pub(super) fn value_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let fields = self.session.live_fields();
        if fields.is_empty() {
            self.bar.rect = Rect::NOTHING;
            return;
        }
        let mut commits: Vec<Commit> = Vec::new();
        let mut cancel = false;
        let mut validate = false;
        // Tab left the last field: on to the first; Shift+Tab left the first:
        // on to the last. The keyboard never leaves the bar.
        let mut wrap: Option<usize> = None;
        let grid = egui::Grid::new("value_rows")
            .num_columns(2)
            .min_col_width(NAME_WIDTH)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                let last = fields.len() - 1;
                for (n, f) in fields.iter().enumerate() {
                    let tab = self.value_field(ui, f, &mut commits, &mut cancel, &mut validate);
                    match tab {
                        Some(false) if n == last => wrap = Some(0),
                        Some(true) if n == 0 => wrap = Some(last),
                        _ => {}
                    }
                    ui.end_row();
                }
            });
        self.bar.rect = grid.response.rect;

        if cancel {
            self.cancel_command();
            return;
        }
        // egui moves the focus on a frame after Tab: the field asks for it
        // again for a few frames, so it ends up there.
        let wrap_id = Id::unique("value_bar_wrap");
        let pending = ctx.data(|d| d.get_temp::<(usize, u8)>(wrap_id));
        if let Some((to, left)) = wrap.map(|to| (to, 3)).or(pending) {
            if let Some(f) = fields.get(to) {
                focus_selecting(ctx, f);
            }
            if left > 1 {
                ctx.data_mut(|d| d.insert_temp(wrap_id, (to, left - 1)));
            } else {
                ctx.data_mut(|d| d.remove_temp::<(usize, u8)>(wrap_id));
            }
            ctx.request_repaint();
        }
        // Enter with the keyboard in no text field (Tab went on past the last
        // field) places the point from the locked values too.
        if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Enter)) {
            validate = true;
        }
        if commits.is_empty() && validate {
            // Enter in a field nothing was typed into: the locked values
            // place the point (the first locked field says them again).
            if let Some(f) = self.session.live_fields().into_iter().find(|f| f.locked) {
                commits.push(Commit {
                    key: f.key,
                    value: Some(f.value),
                    hold: false,
                    typed: None,
                });
            }
        }
        if commits.is_empty() {
            return;
        }
        for c in commits {
            if c.hold {
                self.session.set_live_held(c.key, c.value);
            } else {
                self.session.set_live(c.key, c.value);
            }
            if let Some(text) = c.typed {
                self.session.tell_typed(&text);
            }
        }
        // A new point or element started: type its first value at once.
        let after = self.session.live_fields();
        if let Some(first) = after.first() {
            if after.iter().all(|f| !f.locked) {
                focus_selecting(ctx, first);
            }
        }
    }

    fn value_field(
        &self,
        ui: &mut egui::Ui,
        f: &LiveField,
        commits: &mut Vec<Commit>,
        cancel: &mut bool,
        validate: &mut bool,
    ) -> Option<bool> {
        let lang = self.session.lang;
        let ctx = ui.ctx().clone();
        let id = field_id(f.key);
        let format = self.session.number_format();
        let current = shown(f, &format);
        // While the user edits, the field keeps its text and the live value
        // it started from (marked `EDITED`).
        // A field with the keyboard that nothing was typed into yet still
        // follows the mouse, its whole text selected.
        let stored = ctx.data(|d| d.get_temp::<(String, String)>(id));
        let (mut text, mut original, moved) = match stored.clone() {
            Some((t, o)) if o.starts_with(EDITED) => (t, o, false),
            Some((t, _)) => (current.clone(), current.clone(), t != current),
            None => (current.clone(), current, false),
        };
        // Asked to take the keyboard with its value selected: done now, over
        // the text it is about to show, before it sees what is typed.
        let mark = select_mark(f.key);
        if ctx.memory(|m| m.has_focus(id)) {
            let asked = ctx.data(|d| d.get_temp::<bool>(mark)).is_some();
            if asked {
                ctx.data_mut(|d| d.remove_temp::<bool>(mark));
            }
            if (asked || moved) && !original.starts_with(EDITED) {
                select_all(&ctx, id, &text);
            }
        }
        ui.label(kangal_core::i18n::tr(lang, f.key));
        let mut edit = TextEdit::singleline(&mut text)
            .id(id)
            .desired_width(FIELD_WIDTH)
            .align(egui::Align2::RIGHT_CENTER)
            .font(egui::TextStyle::Monospace);
        if f.locked {
            edit = edit.text_color(accent(ui.visuals().dark_mode));
        }
        // The degree sign sits beside the field, like on the sketch's labels.
        // So does the unit when it is not mm (inches, radians).
        let q = kangal_core::params::ParamKind::of_field(&f.value).map(|k| k.quantity());
        let mut resp = ui
            .horizontal(|ui| {
                let resp = ui.add(edit);
                if let Some(mark) = q.and_then(|q| format.mark(q)) {
                    ui.label(RichText::new(mark).small());
                }
                resp
            })
            .inner;
        if f.locked {
            resp = resp.on_hover_text(kangal_core::i18n::tr(lang, "lf_locked"));
            ui.painter().rect_stroke(
                resp.rect,
                3.0,
                egui::Stroke::new(1.0, accent(ui.visuals().dark_mode)),
                egui::StrokeKind::Inside,
            );
        }
        // Focus by click or Tab selects the whole value, so typing replaces it
        // (focus by typing has the first characters in already).
        if resp.gained_focus() && !resp.changed() {
            select_all(&ctx, id, &text);
        }
        if resp.changed() && !original.starts_with(EDITED) {
            original.insert(0, EDITED);
        }
        // Tab or Shift+Tab pressed in this field, remembered until it loses
        // the keyboard: egui moves the focus for Shift+Tab only on the next
        // frame, when the key is no longer in the input.
        let tab_mark = Id::unique(("value_field_tab", f.key));
        let tab_now = ctx.input(|i| i.key_pressed(Key::Tab).then_some(i.modifiers.shift));
        if resp.has_focus() {
            ctx.data_mut(|d| d.insert_temp(id, (text.clone(), original.clone())));
            if let Some(shift) = tab_now {
                ctx.data_mut(|d| d.insert_temp(tab_mark, shift));
            }
        } else if stored.is_some() {
            ctx.data_mut(|d| d.remove_temp::<(String, String)>(id));
        }
        if !resp.lost_focus() {
            return None;
        }
        let tab = tab_now.or_else(|| ctx.data(|d| d.get_temp::<bool>(tab_mark)));
        ctx.data_mut(|d| d.remove_temp::<bool>(tab_mark));
        // Typed values stay locked until Enter places the point or Esc cancels
        // (as in a sketch tools row): leaving a field with Tab, Shift+Tab or a
        // click on another field locks what was typed and places nothing. A
        // click outside the tool's window (in the view) drops it; the window's
        // rectangle is that of the last frame.
        let (esc, away, enter) = ctx.input(|i| {
            let outside = i
                .pointer
                .interact_pos()
                .is_some_and(|p| !self.settings.rect.contains(p));
            (
                i.key_pressed(Key::Escape),
                i.pointer.any_pressed() && outside,
                i.key_pressed(Key::Enter),
            )
        });
        if esc {
            *cancel = true;
            return None;
        }
        if away {
            return None;
        }
        if text != original {
            if let Some(value) = parse(&self.session.cx.doc, &text, f, &format) {
                commits.push(Commit {
                    key: f.key,
                    value,
                    hold: !enter,
                    typed: Some(text),
                });
            }
        } else if enter {
            *validate = true;
        }
        tab
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{click_at, harness, harness_sized, on_xy, press};
    use super::super::App;
    use crate::files::MemoryFiles;
    use eframe::egui::{self, Key};
    use egui_kittest::kittest::Queryable as _;
    use egui_kittest::Harness;
    use kangal_core::sketch::{ConstraintKind, SketchEntity};
    use kangal_core::DVec2;

    /// Enters a new sketch on the XY plane and lets the camera settle.
    fn sketcher(h: &mut Harness<'static, App>) {
        h.state_mut().session.run("sketch");
        let xy = h.state().session.cx.doc.state.features[0].id;
        h.state_mut().session.click(xy, false);
        h.run_steps(60);
    }

    fn lines(h: &Harness<'static, App>) -> Vec<(DVec2, DVec2)> {
        let sketch = h.state().session.cx.active_sketch.unwrap();
        h.state()
            .session
            .cx
            .doc
            .sketch(sketch)
            .unwrap()
            .elements
            .iter()
            .filter_map(|e| match e.curve {
                SketchEntity::Line { a, b } => Some((a, b)),
                _ => None,
            })
            .collect()
    }

    fn click_xy(h: &mut Harness<'static, App>, x: f64, y: f64) {
        let pos = on_xy(h, x, y);
        click_at(h, pos);
    }

    fn hover_xy(h: &mut Harness<'static, App>, x: f64, y: f64) {
        let pos = on_xy(h, x, y);
        hover_at(h, pos);
    }

    /// The value fields of the running tool: every text input except the
    /// tool search box in the status bar.
    fn value_fields<'a>(
        h: &'a Harness<'static, App>,
    ) -> impl Iterator<Item = egui_kittest::Node<'a>> {
        use egui_kittest::kittest::NodeT as _;
        h.query_all_by_role(egui::Role::TextInput)
            .filter(|n| n.accesskit_node().label().as_deref() != Some("Search tools"))
    }

    fn hover_at(h: &mut Harness<'static, App>, pos: egui::Pos2) {
        h.event(egui::Event::PointerMoved(pos));
        h.run_steps(3);
    }

    /// Types `text` into the n-th value field and presses Enter.
    fn type_into(h: &mut Harness<'static, App>, n: usize, text: &str) {
        let field = value_fields(h).nth(n).unwrap();
        field.click();
        h.run_steps(3);
        value_fields(h).nth(n).unwrap().type_text(text);
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(3);
    }

    fn double_click(h: &mut Harness<'static, App>, label: &str) {
        let pos = h.get_by_label(label).rect().center();
        h.event(egui::Event::PointerMoved(pos));
        h.run_steps(2);
        for pressed in [true, false, true, false] {
            h.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            });
        }
        h.run_steps(3);
    }

    #[test]
    fn the_bar_shows_the_values_of_the_running_tool_and_follows_the_cursor() {
        let mut h = harness();
        sketcher(&mut h);
        assert_eq!(value_fields(&h).count(), 0);
        press(&mut h, "Line");
        assert_eq!(value_fields(&h).count(), 2);
        let at = on_xy(&h, 30.0, 40.0);
        hover_at(&mut h, at);
        let value = |h: &Harness<'static, App>, n: usize| {
            value_fields(h).nth(n).unwrap().value().unwrap_or_default()
        };
        // 30 / 40 land on the 10 mm grid, so the values are exact.
        assert_eq!(value(&h, 0), "30");
        assert_eq!(value(&h, 1), "40");
        click_xy(&mut h, 0.0, 0.0);
        assert_eq!(value_fields(&h).count(), 4);
        hover_at(&mut h, at);
        assert_eq!(value(&h, 2), "50");
        // The old H / V read-out is gone: the numbers are only in the bar.
        assert!(h.query_by_label_contains("H: ").is_none());
        // No tool, no bar.
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert_eq!(value_fields(&h).count(), 0);
    }

    #[test]
    fn typing_a_length_and_an_angle_draws_that_line() {
        let mut h = harness();
        sketcher(&mut h);
        press(&mut h, "Line");
        click_xy(&mut h, 0.0, 0.0);
        type_into(&mut h, 2, "20");
        assert!(h.state().session.live_fields()[2].locked);
        assert!(lines(&h).is_empty(), "a length alone does not finish");
        type_into(&mut h, 3, "90");
        let drawn = lines(&h);
        assert_eq!(drawn.len(), 1, "{drawn:?}");
        let (a, b) = drawn[0];
        assert!(a.distance(DVec2::ZERO) < 1e-9, "{a}");
        assert!(b.distance(DVec2::new(0.0, 20.0)) < 1e-9, "{b}");
        let sketch = h.state().session.cx.active_sketch.unwrap();
        let kinds: Vec<_> = h
            .state()
            .session
            .cx
            .doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .iter()
            .map(|c| c.kind.clone())
            .collect();
        assert!(kinds
            .iter()
            .any(|k| matches!(k, ConstraintKind::Length { value, .. } if *value == 20.0)));
        assert!(kinds
            .iter()
            .any(|k| matches!(k, ConstraintKind::Angle { .. })));
    }

    #[test]
    fn a_typed_length_holds_while_the_mouse_moves_and_a_click_uses_it() {
        let mut h = harness();
        sketcher(&mut h);
        press(&mut h, "Line");
        click_xy(&mut h, 0.0, 0.0);
        type_into(&mut h, 2, "25");
        hover_xy(&mut h, 60.0, 80.0);
        let fields = h.state().session.live_fields();
        assert!(fields[2].locked);
        match fields[2].value {
            kangal_core::command::FieldValue::Length(v) => assert!((v - 25.0).abs() < 1e-9),
            _ => panic!(),
        }
        click_xy(&mut h, 60.0, 80.0);
        let drawn = lines(&h);
        assert_eq!(drawn.len(), 1);
        assert!((drawn[0].0.distance(drawn[0].1) - 25.0).abs() < 1e-9);
    }

    #[test]
    fn emptying_a_locked_field_releases_it_and_esc_cancels() {
        let mut h = harness();
        sketcher(&mut h);
        press(&mut h, "Line");
        click_xy(&mut h, 0.0, 0.0);
        type_into(&mut h, 2, "25");
        assert!(h.state().session.live_fields()[2].locked);
        let field = value_fields(&h).nth(2).unwrap();
        field.click();
        h.run_steps(3);
        h.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
        h.key_press(Key::Backspace);
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert!(!h.state().session.live_fields()[2].locked);
        // Esc inside a field cancels the command, as Esc does everywhere.
        let field = value_fields(&h).nth(2).unwrap();
        field.click();
        h.run_steps(3);
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert_eq!(h.state().session.active_id(), None);
    }

    /// Clicks into the n-th value field and types `text` (no key after it).
    fn type_in(h: &mut Harness<'static, App>, n: usize, text: &str) {
        value_fields(h).nth(n).unwrap().click();
        h.run_steps(3);
        value_fields(h).nth(n).unwrap().type_text(text);
        h.run_steps(2);
    }

    #[test]
    fn tab_after_a_field_moves_on_and_only_enter_places_the_point() {
        // Length and angle typed with Tab between them must not place the line
        // on the Tab that follows the angle.
        let mut h = harness();
        sketcher(&mut h);
        press(&mut h, "Line");
        click_xy(&mut h, 0.0, 0.0);
        hover_xy(&mut h, 20.0, 5.0);
        // Fields: H, V, Length, Angle.
        type_in(&mut h, 2, "10");
        h.key_press(Key::Tab);
        h.run_steps(3);
        assert!(h.state().session.live_fields()[2].locked);
        assert!(lines(&h).is_empty(), "Tab placed the point after Length");
        h.event(egui::Event::Text("30".into()));
        h.run_steps(2);
        h.key_press(Key::Tab);
        h.run_steps(3);
        let fields = h.state().session.live_fields();
        assert!(fields[2].locked && fields[3].locked, "{fields:?}");
        assert!(lines(&h).is_empty(), "Tab placed the point after Angle");
        h.key_press(Key::Enter);
        h.run_steps(3);
        let drawn = lines(&h);
        assert_eq!(drawn.len(), 1, "{drawn:?}");
        let (s, c) = 30f64.to_radians().sin_cos();
        let want = DVec2::new(10.0 * c, 10.0 * s);
        assert!(drawn[0].1.distance(want) < 1e-9, "{drawn:?}");
    }

    #[test]
    fn typing_a_number_starts_in_the_first_field_and_tab_moves_on() {
        let mut h = harness();
        sketcher(&mut h);
        press(&mut h, "Line");
        // Typing a number with nothing focused goes into the first field; Tab
        // locks it and moves on; Enter locks the second: the first point exists
        // and the next point's first field is ready.
        h.event(egui::Event::Text("12".into()));
        h.run_steps(3);
        h.key_press(Key::Tab);
        h.run_steps(3);
        assert!(h.state().session.live_fields()[0].locked);
        h.event(egui::Event::Text("5".into()));
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert_eq!(h.state().session.live_fields().len(), 4, "first point set");
        h.event(egui::Event::Text("30".into()));
        h.run_steps(2);
        h.key_press(Key::Tab);
        h.run_steps(3);
        h.event(egui::Event::Text("5".into()));
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(3);
        let drawn = lines(&h);
        assert_eq!(drawn.len(), 1, "{:?}", h.state().session.live_fields());
        assert!(
            drawn[0].0.distance(DVec2::new(12.0, 5.0)) < 1e-9,
            "{drawn:?}"
        );
        assert!(drawn[0].1.distance(DVec2::new(30.0, 5.0)) < 1e-9);
    }

    fn texts(h: &Harness<'static, App>) -> Vec<String> {
        value_fields(h)
            .map(|n| n.value().unwrap_or_default())
            .collect()
    }

    /// Types a number with the keyboard (into the field that has it, or the
    /// first field when none has it).
    fn keys(h: &mut Harness<'static, App>, text: &str) {
        h.event(egui::Event::Text(text.into()));
        h.run_steps(2);
    }

    fn key(h: &mut Harness<'static, App>, modifiers: egui::Modifiers, key: Key) {
        h.key_press_modifiers(modifiers, key);
        h.run_steps(3);
    }

    fn focused(h: &Harness<'static, App>) -> Option<egui::Id> {
        h.ctx.memory(|m| m.focused())
    }

    /// Profile points typed as H, Tab, V, Enter while the mouse moves between
    /// them.
    fn blade(h: &mut Harness<'static, App>, points: &[(f64, f64)]) {
        for (i, (x, y)) in points.iter().enumerate() {
            // The mouse wanders off between points: H follows it until typed.
            hover_xy(h, 23.3 + 3.3 * i as f64, 11.1 - i as f64);
            let x = format!("{x}");
            keys(h, &x);
            assert_eq!(texts(h)[0], x, "point {i}: typing replaces H");
            key(h, egui::Modifiers::NONE, Key::Tab);
            keys(h, &format!("{y}"));
            key(h, egui::Modifiers::NONE, Key::Enter);
        }
    }

    #[test]
    fn after_a_confirmed_point_typing_replaces_the_whole_h_value() {
        // The H field took the keyboard with the caret at the start (or a part
        // of its text selected), so "42" over "23.3" gave "42.3".
        let mut h = harness();
        sketcher(&mut h);
        press(&mut h, "Profile");
        let points = [(8.124, 2.0), (40.0, 6.0), (42.0, -3.0), (9.0, -2.0)];
        blade(&mut h, &points);
        let drawn = lines(&h);
        assert_eq!(drawn.len(), 3, "{drawn:?}");
        for (n, (a, b)) in drawn.iter().enumerate() {
            let want = |p: (f64, f64)| DVec2::new(p.0, p.1);
            assert!(a.distance(want(points[n])) < 1e-9, "{n}: {drawn:?}");
            assert!(b.distance(want(points[n + 1])) < 1e-9, "{n}: {drawn:?}");
        }
        // The next point's H has the keyboard, all of it selected.
        assert_eq!(focused(&h), Some(super::field_id("lf_h")));
        let shown = texts(&h)[0].clone();
        let state = egui::TextEdit::load_state(&h.ctx, super::field_id("lf_h")).unwrap();
        let range = state.cursor.char_range().unwrap();
        let (lo, hi) = (
            range.primary.index.min(range.secondary.index),
            range.primary.index.max(range.secondary.index),
        );
        assert_eq!((lo.0, hi.0), (0, shown.chars().count()), "{shown:?}");
    }

    #[test]
    fn typed_values_stay_locked_until_enter_whatever_leaves_the_field() {
        // Shift+Tab placed the point at the half-typed values, and leaving a
        // field put the mouse value back into it.
        let mut h = harness();
        sketcher(&mut h);
        press(&mut h, "Profile");
        blade(&mut h, &[(8.0, 2.0), (40.0, 6.0)]);
        assert_eq!(lines(&h).len(), 1);
        hover_xy(&mut h, 30.0, 30.0);
        keys(&mut h, "60");
        key(&mut h, egui::Modifiers::NONE, Key::Tab);
        keys(&mut h, "16");
        key(&mut h, egui::Modifiers::SHIFT, Key::Tab);
        assert_eq!(lines(&h).len(), 1, "Shift+Tab placed the point");
        assert_eq!(focused(&h), Some(super::field_id("lf_h")));
        // The mouse moves on: the typed values stay, and length and angle show
        // the point they make, not the mouse.
        hover_xy(&mut h, 33.0, 37.0);
        let fields = h.state().session.live_fields();
        assert!(fields[0].locked && fields[1].locked, "{fields:?}");
        let t = texts(&h);
        assert_eq!((t[0].as_str(), t[1].as_str()), ("60", "16"));
        let length: f64 = t[2].parse().unwrap();
        assert!(
            (length - DVec2::new(20.0, 10.0).length()).abs() < 1e-3,
            "{t:?}"
        );
        let angle: f64 = t[3].parse().unwrap();
        assert!(
            (angle - 10f64.atan2(20.0).to_degrees()).abs() < 1e-3,
            "{t:?}"
        );
        // Shift+Tab from the first field goes round to the last, still in
        // the bar, and places nothing.
        key(&mut h, egui::Modifiers::SHIFT, Key::Tab);
        assert_eq!(focused(&h), Some(super::field_id("lf_angle")));
        assert_eq!(lines(&h).len(), 1);
        // Enter places the point from the locked values.
        key(&mut h, egui::Modifiers::NONE, Key::Enter);
        let drawn = lines(&h);
        assert_eq!(drawn.len(), 2, "{drawn:?}");
        assert!(
            drawn[1].1.distance(DVec2::new(60.0, 16.0)) < 1e-9,
            "{drawn:?}"
        );
        // A click on another field of the bar locks what was typed and
        // places nothing either.
        type_in(&mut h, 2, "7");
        value_fields(&h).next().unwrap().click();
        h.run_steps(3);
        hover_xy(&mut h, 80.0, 16.0);
        let fields = h.state().session.live_fields();
        assert!(fields[2].locked, "{fields:?}");
        assert_eq!(texts(&h)[2], "7");
        assert_eq!(lines(&h).len(), 2);
        assert_eq!(focused(&h), Some(super::field_id("lf_h")));
    }

    #[test]
    fn snap_grid_and_grid_options_buttons_work() {
        let mut h = harness();
        sketcher(&mut h);
        press(&mut h, "Line");
        // Toggles do not end the running tool.
        press(&mut h, "Snap to Point");
        assert_eq!(h.state().session.checked("snap_to_point"), Some(false));
        press(&mut h, "Grid");
        assert_eq!(h.state().session.checked("grid_display"), Some(false));
        assert_eq!(h.state().session.active_id(), Some("line"));
        press(&mut h, "Grid");
        press(&mut h, "Snap to Point");
        // Grid Options is a dialog with a length and a plain number.
        super::super::tests::menu(&mut h, "SKETCH PALETTE", "Grid Options");
        assert_eq!(h.state().session.active_id(), Some("grid_options"));
        h.get_by_label("Primary spacing");
        h.get_by_label("Graduations");
        press(&mut h, "OK");
        assert_eq!(h.state().session.active_id(), None);
    }

    #[test]
    fn double_clicking_a_tool_repeats_it_until_esc() {
        let mut h = harness();
        sketcher(&mut h);
        double_click(&mut h, "Line");
        assert_eq!(h.state().session.sticky(), Some("line"));
        assert_eq!(h.state().session.active_id(), Some("line"));
        for y in [0.0, 20.0] {
            click_xy(&mut h, 0.0, y);
            click_xy(&mut h, 40.0, y);
            assert_eq!(h.state().session.active_id(), Some("line"));
        }
        assert_eq!(lines(&h).len(), 2, "two lines without pressing Line again");
        // The accessible label stays the command's name; the state shows.
        assert!(h.query_by_label("Line").is_some());
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert_eq!(h.state().session.sticky(), None);
        assert_eq!(h.state().session.active_id(), None);
        // A single click is a single use.
        press(&mut h, "Circle");
        click_xy(&mut h, -30.0, 0.0);
        click_xy(&mut h, -20.0, 0.0);
        assert_eq!(h.state().session.active_id(), None);
        // Another command ends a sticky one.
        double_click(&mut h, "Rectangle");
        assert_eq!(h.state().session.sticky(), Some("rectangle"));
        press(&mut h, "Circle");
        assert_eq!(h.state().session.sticky(), None);
    }

    #[test]
    fn the_values_are_in_the_tools_window_and_the_view_keeps_its_size() {
        for size in [egui::vec2(1280.0, 800.0), egui::vec2(800.0, 600.0)] {
            for &lang in super::super::tests::UI_LANGS {
                for tool in ["line", "rectangle", "circle"] {
                    let mut h = harness_sized(MemoryFiles::default(), size);
                    h.state_mut().session.lang = lang;
                    sketcher(&mut h);
                    let context = format!("{size:?} {lang:?} {tool}");
                    let view = h.state().viewport.rect();
                    // The view starts at the ribbon: no strip between them.
                    let ribbon = h.state().docking.frame.ribbon.expect("the ribbon");
                    assert!(view.top() - ribbon.bottom() < 2.0, "{context}: {view:?}");
                    h.state_mut().session.run(tool);
                    h.run_steps(5);
                    let first = h.state().settings.rect;
                    h.state_mut().session.point(DVec2::new(10.0, 10.0), 0.0);
                    h.run_steps(5);
                    let window = h.state().settings.rect;
                    assert!(value_fields(&h).count() >= 2, "{context}");
                    for field in value_fields(&h) {
                        assert!(window.contains_rect(field.rect()), "{context}");
                    }
                    assert!(view.contains_rect(window), "{context}: {window:?}");
                    // The next step has other values; the window stays put.
                    assert!(
                        (first.right_top() - window.right_top()).length() < 1.0,
                        "{context}: {first:?} {window:?}"
                    );
                    assert!(h.state().settings.place.is_none(), "{context}");
                    // The view does not move when the tool ends.
                    while h.state().session.active_id().is_some() {
                        h.state_mut().session.cancel();
                    }
                    h.run_steps(5);
                    assert_eq!(h.state().viewport.rect(), view, "{context}");
                    assert!(value_fields(&h).next().is_none(), "{context}");
                }
            }
        }
    }
}
