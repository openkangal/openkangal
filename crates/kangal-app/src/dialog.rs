// SPDX-License-Identifier: AGPL-3.0-or-later
//! The command dialog (`Session::dialog`): its rows (`App::field_grid`), the
//! footer OK / Cancel / Preview, and its keyboard: Enter is OK
//! (after the field being typed in has taken its text), Tab and Shift+Tab
//! go round the dialog's own widgets; a number typed while nothing has the
//! keyboard goes into its first value field. Nothing here knows any command.

use super::App;
use eframe::egui::{self, FocusDirection, Id, Key, Modifiers};
use kangal_core::command::{split_more, FieldValue};
use kangal_core::i18n::tr;

/// Keyboard state of the dialog between frames (presentation only).
#[derive(Default)]
pub(super) struct DialogKeys {
    /// Enter was pressed this frame: OK once the rows took what was typed.
    enter: bool,
    /// Where Tab should go when the dialog is drawn: past the start (the
    /// first widget) or back from the end (the last one).
    wrap: Option<FocusDirection>,
    /// Formulas typed into the rows and refused so far (formula_cell.rs).
    pub refusals: u64,
    /// The height of the rows of the open dialog, so they never get lower when
    /// its rows change (a mode with fewer rows): the footer (OK, Cancel) does
    /// not move up under the mouse.
    rows_floor: Option<RowsFloor>,
    /// The first value field of the dialog as last drawn (`value_cell` notes
    /// it while `noting_first` is on): a number typed with nothing focused
    /// goes there.
    pub first_value: Option<Id>,
    /// The dialog's rows are being drawn: `value_cell` notes the first
    /// value field.
    pub noting_first: bool,
    /// Text typed with nothing focused, held for one frame while the first
    /// value field takes the keyboard and selects its text: replayed into
    /// it on the next frame, so it replaces the value.
    typed: Option<String>,
    /// The height of the open dialog besides its rows (title bar, error
    /// line, footer, margins), as last drawn.
    frame: Option<f32>,
    /// The footer button the mouse went down on, and where.
    pressed: Option<(Footer, egui::Pos2)>,
}

/// The buttons below the rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Footer {
    Ok,
    Cancel,
    Preview,
}

/// How far the mouse may move between press and release of a click.
const CLICK_REACH: f32 = 6.0;

/// The rows of the open dialog between frames (`DialogKeys::rows_floor`).
struct RowsFloor {
    /// The window the rows are in (the modes of a tool share one).
    window: &'static str,
    /// The keys of the rows last drawn.
    keys: Vec<&'static str>,
    /// The height the rows had before their keys last changed: the least
    /// they are drawn with.
    floor: f32,
    /// The height the rows were last drawn with.
    last: f32,
}

/// The dialog grid's id salt (`App::field_grid`; the formula line of a
/// row is open on it, formula_cell.rs).
const GRID: &str = "fields";

/// The height of a dialog besides its rows until it was drawn once: title
/// bar, error line, footer and margins.
const DIALOG_FRAME: f32 = 140.0;
/// Above a dialog in its first place.
const TOP_GAP: f32 = 10.0;

impl App {
    /// Takes Enter for the open dialog, before any widget sees it: a focused
    /// button (f(x), a check box) must not take it as a press, and a field
    /// being typed in takes its text when it loses the keyboard here. Called
    /// from `shortcuts` at the start of the frame.
    pub(super) fn dialog_enter(&mut self, ctx: &egui::Context) {
        self.dialog_keys.enter = false;
        let modal = self.session.confirm.is_some();
        if modal || !self.session.request().dialog || self.viewport.grip_entry_open() {
            return;
        }
        if !ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            return;
        }
        self.dialog_keys.enter = true;
        // The field (a value, a name, a formula line) commits as it loses
        // the keyboard while it is drawn this frame.
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }

    /// A number typed into an open dialog while nothing has the keyboard goes
    /// into its first value field, replacing the value, since the
    /// first value of a definition dialog is ready to be typed over. The field
    /// takes the keyboard (and selects its text) this frame; the text is
    /// replayed into it on the next one. Called from `shortcuts` before the
    /// widgets are drawn; a sketch tool's value bar goes first
    /// (`start_typing`). True when the typed number went to the dialog (its
    /// digit keys are then no shortcuts).
    pub(super) fn dialog_typing(&mut self, ctx: &egui::Context) -> bool {
        if let Some(text) = self.dialog_keys.typed.take() {
            ctx.input_mut(|i| i.events.insert(0, egui::Event::Text(text)));
            return true;
        }
        let modal = self.session.confirm.is_some();
        if modal || !self.session.request().dialog || !self.session.live_fields().is_empty() {
            return false;
        }
        let Some(first) = self.dialog_keys.first_value else {
            return false;
        };
        if ctx.memory(|m| m.focused().is_some()) {
            return false;
        }
        let numeric =
            |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || "-+.,".contains(c));
        let typed: String = ctx.input_mut(|i| {
            let mut typed = String::new();
            i.events.retain(|e| match e {
                egui::Event::Text(t) if numeric(t) => {
                    typed.push_str(t);
                    false
                }
                _ => true,
            });
            typed
        });
        if typed.is_empty() {
            return false;
        }
        // During the drag of an arrow in the view it is that value.
        if self.viewport.grip_takes_typing(&mut self.session, &typed) {
            ctx.request_repaint();
            return true;
        }
        ctx.memory_mut(|m| m.request_focus(first));
        self.dialog_keys.typed = Some(typed);
        ctx.request_repaint();
        true
    }

    /// Tab came with the keyboard nowhere while a dialog is open: to its
    /// first widget, or to the last one (`back`), as it goes round inside.
    pub(super) fn tab_into_dialog(&mut self, back: bool) {
        self.dialog_keys.wrap = Some(match back {
            true => FocusDirection::Previous,
            false => FocusDirection::Next,
        });
    }

    /// Is footer button `which`, drawn as `resp`, clicked? The press takes
    /// the keyboard from the field being typed in: its value is taken, and
    /// rows that come or go with it move the button. The click is meant for
    /// the button that was pressed, wherever it is at the release.
    fn footer_clicked(&mut self, which: Footer, resp: &egui::Response) -> bool {
        let (pressed, released, at, latest) = resp.ctx.input(|i| {
            let p = &i.pointer;
            (
                p.primary_pressed(),
                p.primary_released(),
                p.press_origin(),
                p.latest_pos(),
            )
        });
        if let (true, true, Some(at)) = (pressed, resp.is_pointer_button_down_on(), at) {
            self.dialog_keys.pressed = Some((which, at));
        }
        let held = (self.dialog_keys.pressed).filter(|(w, _)| released && *w == which);
        if held.is_some() {
            self.dialog_keys.pressed = None;
        }
        let near = |(_, from): (Footer, egui::Pos2)| {
            latest.is_some_and(|to| from.distance(to) <= CLICK_REACH)
        };
        resp.clicked() || held.is_some_and(near)
    }

    /// The dialog of the active command, built from its field list.
    pub(super) fn dialog(&mut self, ctx: &egui::Context) {
        let Some(fields) = self.session.dialog() else {
            self.dialog_rect = egui::Rect::NOTHING;
            self.dialog_keys.enter = false;
            self.dialog_keys.wrap = None;
            self.dialog_keys.rows_floor = None;
            self.dialog_keys.first_value = None;
            self.dialog_keys.typed = None;
            self.dialog_keys.frame = None;
            self.dialog_keys.pressed = None;
            // The formula line of a row belongs to that run of the command:
            // the next one opens without it.
            if self.formula_edit.is_on_grid(GRID) {
                self.formula_edit = Default::default();
            }
            return;
        };
        let lang = self.session.lang;
        if let Some(key) = self.session.cx.formula_open.take() {
            self.open_formula_line(GRID, key);
        }
        let id = self.session.active_id().unwrap_or_default();
        let title = kangal_core::i18n::dialog_title(lang, id);
        let mut changes: Vec<(&'static str, FieldValue)> = Vec::new();
        let (mut ok, mut cancel, mut preview) = (false, false, false);
        let refused_before = self.dialog_keys.refusals;
        let wrap = self.dialog_keys.wrap.take();
        let waiting = self.session.preview_waiting();
        // The modes of one tool share a window: the same place and identity
        // when the mode (and with it the title) changes.
        let window_id = kangal_core::workbench::mode_family(id).map_or(id, |f| f.name);
        // Room for the rows: the 3D view less the title bar, the error line
        // (one that wraps too), the footer and the margins, as measured.
        let frame = self.dialog_keys.frame.unwrap_or(DIALOG_FRAME);
        let rows_height = (self.viewport.rect().height() - TOP_GAP - frame).max(120.0);
        // Only a change of the rows keeps the height they had: with the same
        // rows the window follows them (a label that wraps while the window
        // settles its width is no height to keep).
        let keys: Vec<&'static str> = fields.iter().map(|f| f.key).collect();
        let kept = match &self.dialog_keys.rows_floor {
            Some(r) if r.window == window_id && r.keys == keys => r.floor,
            Some(r) if r.window == window_id => r.floor.max(r.last),
            _ => 0.0,
        };
        let floor = kept.min(rows_height);
        let mut rows_drawn = 0.0;
        let mut rows_shown = 0.0;
        let shown = egui::Window::new(title)
            .id(Id::unique(("command_dialog", window_id)))
            .collapsible(false)
            .resizable(false)
            // Top right of the 3D view, left of the compass, below the ribbon.
            .pivot(egui::Align2::RIGHT_TOP)
            .default_pos(
                self.viewport.rect().right_top() + egui::vec2(-super::DIALOG_RIGHT_MARGIN, TOP_GAP),
            )
            .show(ctx, |ui| {
                let start = ui.make_persistent_id("dialog_focus_start");
                let end = ui.make_persistent_id("dialog_focus_end");
                if wrap == Some(FocusDirection::Next) {
                    // Tab past the last widget: on to the first one (the
                    // stop passes the focus on as it is drawn).
                    ui.memory_mut(|m| {
                        m.request_focus(start);
                        m.move_focus(FocusDirection::Next);
                    });
                }
                focus_stop(ui, start);
                // The rows scroll when the window is too low for them: the
                // footer stays on screen (Options in a small window).
                // They get no lower than they need while there is room: a
                // window lays out in the height it had, and its footer would
                // be cut off until it caught up.
                let usual = super::scroll_cue::show_bar(ui);
                let rows = egui::ScrollArea::vertical()
                    .max_height(rows_height)
                    .min_scrolled_height(rows_height)
                    .show(ui, |ui| {
                        ui.spacing_mut().scroll = usual;
                        ui.set_min_height(floor);
                        self.dialog_keys.noting_first = true;
                        self.dialog_keys.first_value = None;
                        let width = Some(super::tool_settings::VALUE_WIDTH);
                        if let Some(pages) = self.session.dialog_pages() {
                            self.paged_rows(ui, GRID, &fields, &pages, rows_height, &mut changes);
                        } else if let Some(columns) = self.session.dialog_columns() {
                            let height = rows_height;
                            self.column_rows(ui, GRID, &fields, &columns, height, &mut changes);
                        } else {
                            // The refinements wait under More.
                            let (rows, more) = split_more(&fields);
                            self.field_grid(ui, GRID, rows, &mut changes, width);
                            if !more.is_empty() {
                                self.more_section(ui, |app, ui| {
                                    app.field_grid(ui, GRID, more, &mut changes, width);
                                });
                            }
                        }
                        self.dialog_keys.noting_first = false;
                        // A window's first (sizing) pass lays out wider
                        // and taller than it will be: not a height to keep.
                        if !ui.is_sizing_pass() {
                            rows_drawn = ui.min_rect().height();
                        }
                    });
                rows_shown = rows.inner_rect.height();
                if let Some(error) = self.session.error {
                    ui.colored_label(
                        crate::tree_icons::failed_text(ui.visuals().dark_mode),
                        tr(lang, error),
                    );
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let resp = ui.button(tr(lang, "ok"));
                    ok = self.footer_clicked(Footer::Ok, &resp);
                    let resp = ui.button(tr(lang, "cancel"));
                    cancel = self.footer_clicked(Footer::Cancel, &resp);
                    // Marked while the result of the values is not shown
                    // (Live preview off, `Session::preview_waiting`).
                    let button = egui::Button::new(tr(lang, "preview")).selected(waiting);
                    let resp = ui.add(button);
                    let resp = if waiting {
                        resp.on_hover_text(tr(lang, "preview_waiting"))
                    } else {
                        resp
                    };
                    preview = self.footer_clicked(Footer::Preview, &resp);
                });
                if wrap == Some(FocusDirection::Previous) {
                    // Shift+Tab before the first widget: back to the last one.
                    ui.memory_mut(|m| {
                        m.request_focus(end);
                        m.move_focus(FocusDirection::Previous);
                    });
                }
                focus_stop(ui, end);
                // Tab reached one of the stops: go round on the next frame.
                // (Not in the frame that goes round: the stop it starts from
                // still has the keyboard until the next frame.)
                let focused = ui.memory(|m| m.focused()).filter(|_| wrap.is_none());
                if focused == Some(end) {
                    self.dialog_keys.wrap = Some(FocusDirection::Next);
                } else if focused == Some(start) {
                    self.dialog_keys.wrap = Some(FocusDirection::Previous);
                }
                if self.dialog_keys.wrap.is_some() {
                    ui.ctx().request_repaint();
                }
            });
        let before = std::mem::replace(
            &mut self.dialog_rect,
            shown.map_or(egui::Rect::NOTHING, |s| s.response.rect),
        );
        self.dialog_keys.frame = Some((self.dialog_rect.height() - rows_shown).max(0.0));
        // The window catches up with its content on the next frame, which
        // must not wait for the mouse to move.
        if before.size() != self.dialog_rect.size() {
            ctx.request_repaint();
        }
        self.dialog_keys.rows_floor = Some(RowsFloor {
            window: window_id,
            keys,
            floor: kept,
            last: rows_drawn.max(floor),
        });
        for (key, value) in changes {
            let button = matches!(value, FieldValue::Button { .. });
            if button && kangal_core::progress::is_long_button(key) {
                self.long(super::long_ops::Kind::Check, move |ws| {
                    ws.set_field(key, value);
                    // What the button asked the workspace to do is the
                    // long part of some.
                    ws.carry_out_orders();
                });
            } else if button && self.session.preview_due() {
                // It may read the result, which is still to be computed.
                self.long(super::long_ops::Kind::Update, move |ws| {
                    ws.set_field(key, value);
                });
            } else {
                use super::long_ops::Kind::{Command, Value};
                let kind = if button { Command } else { Value };
                self.event(kind, "", move |ws| ws.set_field(key, value));
            }
        }
        // Enter is OK, unless what was typed was refused (a formula the
        // parameters do not allow): the dialog stays with the reason shown.
        let enter = std::mem::take(&mut self.dialog_keys.enter)
            && self.dialog_keys.refusals == refused_before
            && self.session.enter_closes();
        // OK and Preview compute the feature, maybe long (long_ops.rs).
        if ok || enter {
            if self.jobs.on_worker() {
                self.held_input.answered(self.dialog_rect);
            }
            self.long(super::long_ops::Kind::Update, |ws| ws.ok());
        } else if cancel {
            self.event(super::long_ops::Kind::Command, "", |ws| ws.cancel());
        } else if preview {
            self.long(super::long_ops::Kind::Update, |ws| ws.preview_now());
        }
    }
}

/// An invisible stop for the keyboard at the start or the end of the dialog:
/// Tab reaching it goes round to the other end. Registered for the keyboard
/// once, by `interact` (a second registration would take the focus that the
/// stop passes on).
fn focus_stop(ui: &mut egui::Ui, id: Id) {
    let rect = egui::Rect::from_min_size(ui.cursor().min, egui::Vec2::ZERO);
    ui.interact(rect, id, egui::Sense::FOCUSABLE);
}
