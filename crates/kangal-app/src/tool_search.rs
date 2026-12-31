// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tool search box at the right end of the status bar: a text box whose
//! result list (drawn by `kangal_core::tool_search`) opens above it. Generic: every
//! row is a command id; starting one is `Session::run`.

use super::{icons, tr, App};
use eframe::egui::{self, Align2, Color32, Key, Modifiers, Rect, Sense, Stroke, Vec2};
use kangal_core::tool_search::{command_line_text, CommandLineResult, ToolHit};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// Rows shown at most.
const MAX_ROWS: usize = 10;
/// Width of the box and of the list, in points.
const BOX_WIDTH: f32 = 220.0;
const LIST_WIDTH: f32 = 440.0;

/// Side of a row's pin toggle, points.
const PIN: f32 = 20.0;
/// Why a tool cannot start.
const NOTE: Color32 = Color32::from_rgb(230, 170, 60);
/// How long the toolbar of a found tool is highlighted, seconds.
const FLASH: f64 = 1.6;

/// State of the box.
pub struct ToolSearch {
    /// The toolbar of the tool chosen last and until when it is highlighted.
    pub flash: Option<(&'static str, f64)>,
    /// What the user typed.
    pub query: String,
    /// The highlighted row.
    selected: usize,
    /// Select the text when the box takes the focus (Ctrl+K).
    select_all: bool,
    /// Where the list was drawn last frame (a click on a row is not "elsewhere").
    list: Rect,
    /// Whether the box had the focus when it was drawn last.
    had_focus: bool,
    /// Why the last `c:` line did not run (shown beside the box until the
    /// text changes).
    pub note: Option<String>,
    /// Tells what came of the tool started here last.
    ran: Option<Receiver<Ran>>,
}

/// What came of a tool started here.
enum Ran {
    /// This tool, and the toolbar it lives in.
    Found(&'static str, Option<&'static str>),
    /// A `c:` line.
    Line(CommandLineResult),
}

impl Default for ToolSearch {
    fn default() -> Self {
        ToolSearch {
            query: String::new(),
            selected: 0,
            select_all: false,
            list: Rect::NOTHING,
            had_focus: false,
            note: None,
            ran: None,
            flash: None,
        }
    }
}

impl ToolSearch {
    /// The highlighted row (for tests).
    #[cfg(test)]
    pub fn selected(&self) -> usize {
        self.selected
    }
}

fn box_id() -> egui::Id {
    egui::Id::unique("tool_search_box")
}

impl App {
    fn search_focused(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|m| m.has_focus(box_id()))
    }

    /// Clears the box and gives the keyboard back to the program.
    fn search_close(&mut self, ctx: &egui::Context) {
        self.search.query.clear();
        self.search.note = None;
        self.search.selected = 0;
        ctx.memory_mut(|m| m.surrender_focus(box_id()));
    }

    /// Keys of the box: Ctrl+K puts the cursor in it; while it has the focus
    /// Up / Down move, Enter starts the highlighted tool, Esc closes, F2 opens
    /// the library entry. Consumed keys reach nothing else, and while the box
    /// has the focus `shortcuts` ignores the keyboard altogether.
    pub(super) fn search_keys(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            self.search.select_all = true;
            ctx.memory_mut(|m| m.request_focus(box_id()));
        }
        if !self.search_focused(ctx) {
            // egui drops the focus on Esc before the program sees the key: the
            // Esc is the box's, it must not cancel the running tool.
            if self.search.had_focus
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
            {
                self.search_close(ctx);
            }
            return;
        }
        let (down, up, enter, esc, f2) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
                i.consume_key(Modifiers::NONE, Key::F2),
            )
        });
        // A command line runs the command it names, not the highlighted row;
        // an unknown or unavailable one keeps its text and says why.
        if enter && command_line_text(&self.search.query).is_some() {
            let (tell, ran) = channel();
            self.search.ran = Some(ran);
            let line = self.search.query.clone();
            self.event(super::long_ops::Kind::Command, "", move |ws| {
                let _ = tell.send(Ran::Line(ws.run_command_line(&line)));
            });
            self.follow_started(ctx);
            return;
        }
        let hits = self.session.search_tools(&self.search.query);
        let shown = hits.len().min(MAX_ROWS);
        if shown > 0 {
            let last = shown - 1;
            self.search.selected = self.search.selected.min(last);
            if down {
                self.search.selected = (self.search.selected + 1).min(last);
            }
            if up {
                self.search.selected = self.search.selected.saturating_sub(1);
            }
        }
        if esc {
            self.search_close(ctx);
            return;
        }
        let Some(hit) = hits.get(self.search.selected) else {
            return;
        };
        if f2 {
            self.library.show(Some(hit.id));
            self.search_close(ctx);
        } else if enter && hit.enabled {
            self.start_found(ctx, hit.id);
            self.search_close(ctx);
        }
    }

    /// Starts the tool chosen in the list and shows where it lives: its
    /// toolbar is highlighted for a moment (`paint_found`); the session says
    /// in the status line when it has no button in sight.
    fn start_found(&mut self, ctx: &egui::Context, id: &'static str) {
        let (tell, ran) = channel();
        self.search.ran = Some(ran);
        self.event(super::long_ops::Kind::Command, id, move |ws| {
            let _ = tell.send(Ran::Found(id, ws.run_found(id)));
        });
        self.follow_started(ctx);
    }

    /// What was started here has run, on the worker maybe: shows what came of
    /// it.
    fn follow_started(&mut self, ctx: &egui::Context) {
        let ran = self.search.ran.as_ref().map(|r| r.try_recv());
        let ran = match ran {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(ran) => ran.ok(),
        };
        self.search.ran = None;
        match ran {
            Some(Ran::Found(id, group)) => self.flash_found(ctx, id, group),
            Some(Ran::Line(CommandLineResult::Started(_))) => self.search_close(ctx),
            Some(Ran::Line(CommandLineResult::Unknown)) => {
                let text = command_line_text(&self.search.query).unwrap_or_default();
                let unknown = tr(self.session.lang, "search_cmd_unknown");
                self.search.note = Some(unknown.replace("{}", text));
            }
            Some(Ran::Line(CommandLineResult::Unavailable(_, why))) => {
                self.search.note = Some(why);
            }
            None => {}
        }
    }

    fn flash_found(&mut self, ctx: &egui::Context, id: &'static str, group: Option<&'static str>) {
        if let Some(group) = group {
            let now = ctx.input(|i| i.time);
            self.search.flash = Some((group, now + FLASH));
            // A shown toolbar that was not drawn is in an overflow menu.
            let drawn = self.docking.frame.bars.iter().any(|b| b.1 == group);
            let wb = self.session.cx.workbench;
            let shown = self
                .session
                .ribbon
                .layout()
                .toolbars(wb)
                .iter()
                .find(|t| t.name == group)
                .is_some_and(|t| self.session.ribbon.group_shown(wb, t));
            if shown && !drawn {
                self.session.note_found_in_overflow(id, group);
            }
        }
    }

    /// The highlight of the toolbar of the tool found last, fading out.
    pub(super) fn paint_found(&mut self, ctx: &egui::Context) {
        self.follow_started(ctx);
        let Some((group, until)) = self.search.flash else {
            return;
        };
        let now = ctx.input(|i| i.time);
        if now > until {
            self.search.flash = None;
            return;
        }
        if let Some(bar) = self.docking.frame.bars.iter().find(|b| b.1 == group) {
            let accent = icons::accent(ctx.global_style().visuals.dark_mode);
            let fade = ((until - now) / FLASH).clamp(0.0, 1.0) as f32;
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::unique("tool_search_found"),
            ));
            painter.rect_stroke(
                bar.2.expand(2.0),
                4.0,
                egui::Stroke::new(2.5, accent.gamma_multiply(fade)),
                egui::StrokeKind::Outside,
            );
            painter.rect_filled(bar.2, 4.0, accent.gamma_multiply(0.15 * fade));
        }
        ctx.request_repaint();
    }

    /// The box, drawn at the right end of the status bar, and its result list.
    pub(super) fn tool_search_box(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let lang = self.session.lang;
        let mut edit = egui::TextEdit::singleline(&mut self.search.query)
            .id(box_id())
            .hint_text(tr(lang, "search_hint"))
            .desired_width(BOX_WIDTH);
        edit = edit.margin(egui::Margin::symmetric(4, 1));
        let mut out = edit.show(ui);
        if std::mem::take(&mut self.search.select_all) {
            let len = self.search.query.chars().count();
            out.state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(len),
                )));
            out.state.store(&ctx, box_id());
        }
        if out.response.changed() {
            self.search.selected = 0;
            self.search.note = None;
        }
        if let Some(note) = &self.search.note {
            ui.colored_label(crate::ink::text(NOTE, ui.visuals()), note);
        }
        out.response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr(lang, "search_tools"))
        });
        self.search.had_focus = out.response.has_focus();
        let pointer_in_list = ctx.input(|i| {
            i.pointer
                .hover_pos()
                .is_some_and(|p| self.search.list.contains(p))
        });
        let open =
            !self.search.query.trim().is_empty() && (out.response.has_focus() || pointer_in_list);
        if !open {
            self.search.list = Rect::NOTHING;
            return;
        }
        let hits = self.session.search_tools(&self.search.query);
        let area = egui::Area::new(egui::Id::unique("tool_search_list"))
            .order(egui::Order::Foreground)
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(out.response.rect.right_top() + egui::vec2(0.0, -6.0))
            .show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(LIST_WIDTH);
                    self.search_rows(ui, &hits);
                });
            });
        self.search.list = area.response.rect;
    }

    fn search_rows(&mut self, ui: &mut egui::Ui, hits: &[ToolHit]) {
        let lang = self.session.lang;
        ui.spacing_mut().item_spacing.y = 2.0;
        if hits.is_empty() {
            ui.weak(tr(lang, "search_none"));
            return;
        }
        let command_line = command_line_text(&self.search.query).is_some();
        let mut start: Option<&'static str> = None;
        let mut pin: Option<&'static str> = None;
        for (i, hit) in hits.iter().take(MAX_ROWS).enumerate() {
            let height = if hit.enabled { 26.0 } else { 40.0 };
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
            // The pin toggle at the right end: Show in the ribbon.
            let pin_rect = Rect::from_center_size(
                egui::pos2(rect.right() - PIN / 2.0 - 2.0, rect.top() + 13.0),
                Vec2::splat(PIN),
            );
            let pin_resp = hit.pin.map(|pinned| {
                let r = ui.interact(
                    pin_rect,
                    ui.scope_id().with(("search_pin", hit.id)),
                    Sense::click(),
                );
                let label = super::ribbon_menu::pin_label(lang, hit.id);
                r.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::CheckBox, true, pinned, &label)
                });
                (r, pinned)
            });
            if let Some((r, _)) = &pin_resp {
                if r.clicked() {
                    pin = Some(hit.id);
                }
            }
            let resp = match &pin_resp {
                Some((r, _)) => resp.on_hover_text_at_pointer(if r.hovered() {
                    tr(lang, "search_pin")
                } else {
                    ""
                }),
                None => resp,
            };
            if resp.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                self.search.selected = i;
            }
            self.command_menu_on(&resp, hit.id);
            let on_pin = pin_resp.as_ref().is_some_and(|(r, _)| r.hovered());
            if resp.clicked() && hit.enabled && !on_pin {
                start = Some(hit.id);
            }
            let label = match &hit.reason {
                Some(why) => format!("{}, {}, {}", hit.name, hit.location, why),
                None => format!("{}, {}", hit.name, hit.location),
            };
            let enabled = hit.enabled;
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.clone())
            });
            let visuals = ui.visuals();
            let selected = i == self.search.selected;
            if selected {
                ui.painter()
                    .rect_filled(rect, 3.0, visuals.selection.bg_fill.gamma_multiply(0.6));
            }
            let (fg, weak) = if hit.enabled {
                (visuals.text_color(), visuals.weak_text_color())
            } else {
                (visuals.weak_text_color(), visuals.weak_text_color())
            };
            let icon =
                Rect::from_center_size(rect.left_top() + egui::vec2(16.0, 13.0), Vec2::splat(22.0));
            if icons::has(hit.id) {
                icons::paint(
                    hit.id,
                    ui.painter(),
                    icons::inset(icon, 18.0),
                    fg,
                    hit.enabled,
                );
            }
            let font = egui::TextStyle::Body.resolve(ui.style());
            let small = egui::TextStyle::Small.resolve(ui.style());
            let top = rect.top() + 13.0;
            // A command line teaches the ids: show it after the name.
            let name_rect = ui.painter().text(
                egui::pos2(rect.left() + 34.0, top),
                Align2::LEFT_CENTER,
                &hit.name,
                font,
                fg,
            );
            let mut after = name_rect.right();
            if command_line {
                let id_rect = ui.painter().text(
                    egui::pos2(after + 8.0, top),
                    Align2::LEFT_CENTER,
                    hit.id,
                    small.clone(),
                    weak,
                );
                after = id_rect.right();
            }
            // The shortcut it has now, the user's bindings included.
            if let Some(keys) = hit.shortcut.as_ref().filter(|_| !command_line) {
                ui.painter().text(
                    egui::pos2(after + 8.0, top),
                    Align2::LEFT_CENTER,
                    keys,
                    small.clone(),
                    weak,
                );
            }
            let location_end = if hit.pin.is_some() {
                pin_rect.left() - 4.0
            } else {
                rect.right() - 6.0
            };
            ui.painter().text(
                egui::pos2(location_end, top),
                Align2::RIGHT_CENTER,
                &hit.location,
                small.clone(),
                weak,
            );
            if let Some((r, pinned)) = &pin_resp {
                paint_pin(ui.painter(), pin_rect, *pinned, r.hovered(), fg);
            }
            if let Some(reason) = &hit.reason {
                ui.painter().text(
                    egui::pos2(rect.left() + 34.0, rect.top() + 29.0),
                    Align2::LEFT_CENTER,
                    reason,
                    small,
                    crate::ink::text(NOTE, ui.visuals()),
                );
            }
        }
        ui.separator();
        ui.weak(tr(
            lang,
            if command_line {
                "search_cmd_hint"
            } else {
                "search_f2"
            },
        ));
        if let Some(id) = pin {
            // The list stays open: more can be pinned.
            self.session.toggle_search_pin(id);
        }
        if let Some(id) = start {
            let ctx = ui.ctx().clone();
            self.start_found(&ctx, id);
            self.search_close(&ctx);
        }
    }
}

/// A pin: filled in the accent colour when the tool is a ribbon button,
/// an outline otherwise.
fn paint_pin(painter: &egui::Painter, rect: Rect, pinned: bool, hovered: bool, fg: Color32) {
    if hovered {
        painter.rect_filled(rect, 3.0, fg.gamma_multiply(0.15));
    }
    let c = rect.center();
    let k = rect.width() / 20.0;
    let color = if pinned {
        icons::accent(!crate::ink::is_dark(fg))
    } else {
        fg.gamma_multiply(0.7)
    };
    let head =
        egui::Rect::from_center_size(c + egui::vec2(0.0, -3.0 * k), egui::vec2(8.0 * k, 7.0 * k));
    if pinned {
        painter.rect_filled(head, 1.5, color);
    } else {
        painter.rect_stroke(head, 1.5, Stroke::new(1.2, color), egui::StrokeKind::Inside);
    }
    painter.line_segment(
        [
            c + egui::vec2(-6.0 * k, 0.5 * k),
            c + egui::vec2(6.0 * k, 0.5 * k),
        ],
        Stroke::new(1.5, color),
    );
    painter.line_segment(
        [c + egui::vec2(0.0, 0.5 * k), c + egui::vec2(0.0, 7.0 * k)],
        Stroke::new(1.5, color),
    );
}
