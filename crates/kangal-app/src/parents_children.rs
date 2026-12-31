// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Parents/Children window (docs/design/features.md §15): the feature in
//! the middle, its parents on the left and its children on the right, as boxes
//! joined by lines. What it shows is the session's
//! (`Session::parents_children`); a double-click on a box recentres on it.
//! Read-only: nothing here edits the part.

use super::App;
use eframe::egui::{self, Align2, Key, Rect, Sense, Stroke, StrokeKind};
use kangal_core::doc::FeatureId;
use kangal_core::i18n::tr;

const BOX: egui::Vec2 = egui::vec2(120.0, 26.0);
const COLUMN_GAP: f32 = 70.0;
const ROW_GAP: f32 = 10.0;

impl App {
    /// The window, while the session has it open.
    pub(super) fn parents_children_window(&mut self, ctx: &egui::Context) {
        let Some(pc) = self.session.parents_children() else {
            return;
        };
        let lang = self.session.lang;
        let name = |id: FeatureId| {
            self.session
                .cx
                .doc
                .feature(id)
                .map_or_else(String::new, |f| f.name.clone())
        };
        let parents: Vec<(FeatureId, String)> = pc.parents.iter().map(|&p| (p, name(p))).collect();
        let children: Vec<(FeatureId, String)> =
            pc.children.iter().map(|&c| (c, name(c))).collect();
        let center = (pc.center, name(pc.center));

        let mut open = true;
        let mut recenter = None;
        let mut close = false;
        let view = self.viewport.rect();
        egui::Window::new(tr(lang, "parents_children_title"))
            .id(egui::Id::unique("parents_children"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            // Clear of the tree, which floats at the left of the view.
            .pivot(Align2::CENTER_TOP)
            .default_pos(view.center_top() + egui::vec2(60.0, 60.0))
            .constrain_to(view)
            .show(ctx, |ui| {
                ui.label(tr(lang, "pc_intro"));
                ui.add_space(4.0);
                let rows = parents.len().max(children.len()).max(1) as f32;
                let height = rows * (BOX.y + ROW_GAP) + 24.0;
                let width = 3.0 * BOX.x + 2.0 * COLUMN_GAP;
                let (area, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
                let painter = ui.painter_at(area);
                let text = ui.visuals().text_color();
                let weak = ui.visuals().weak_text_color();
                // Column headings.
                let heading_y = area.top() + 8.0;
                for (i, key) in ["pc_parents", "", "pc_children"].into_iter().enumerate() {
                    if key.is_empty() {
                        continue;
                    }
                    let x = area.left() + i as f32 * (BOX.x + COLUMN_GAP) + BOX.x / 2.0;
                    painter.text(
                        egui::pos2(x, heading_y),
                        Align2::CENTER_CENTER,
                        tr(lang, key),
                        egui::FontId::proportional(12.0),
                        weak,
                    );
                }
                let top = area.top() + 24.0;
                let column = |i: usize, n: usize| -> Vec<Rect> {
                    let x = area.left() + i as f32 * (BOX.x + COLUMN_GAP);
                    let used = n as f32 * (BOX.y + ROW_GAP) - ROW_GAP;
                    let y0 = top + ((rows * (BOX.y + ROW_GAP) - ROW_GAP) - used).max(0.0) / 2.0;
                    (0..n)
                        .map(|k| {
                            Rect::from_min_size(
                                egui::pos2(x, y0 + k as f32 * (BOX.y + ROW_GAP)),
                                BOX,
                            )
                        })
                        .collect()
                };
                let left = column(0, parents.len());
                let middle = column(1, 1)[0];
                let right = column(2, children.len());
                let line = Stroke::new(1.0, weak);
                for r in &left {
                    painter.line_segment([r.right_center(), middle.left_center()], line);
                }
                for r in &right {
                    painter.line_segment([middle.right_center(), r.left_center()], line);
                }
                let mut boxed = |ui: &mut egui::Ui,
                                 rect: Rect,
                                 (id, label): &(FeatureId, String),
                                 main: bool| {
                    let resp =
                        ui.interact(rect, ui.scope_id().with(("pc_box", id.0)), Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
                    let fill = if main {
                        ui.visuals().selection.bg_fill
                    } else if resp.hovered() {
                        ui.visuals().widgets.hovered.bg_fill
                    } else {
                        ui.visuals().widgets.inactive.bg_fill
                    };
                    let painter = ui.painter_at(area);
                    painter.rect_filled(rect, 3.0, fill);
                    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, text), StrokeKind::Inside);
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        label,
                        egui::FontId::proportional(13.0),
                        if main {
                            crate::ink::on_selection(ui.visuals())
                        } else {
                            text
                        },
                    );
                    // As the tree does: a quick third click still counts.
                    if resp.double_clicked() || resp.triple_clicked() {
                        recenter = Some(*id);
                    }
                };
                for (rect, f) in left.iter().zip(&parents) {
                    boxed(ui, *rect, f, false);
                }
                boxed(ui, middle, &center, true);
                for (rect, f) in right.iter().zip(&children) {
                    boxed(ui, *rect, f, false);
                }
                let none = |painter: &egui::Painter, i: usize| {
                    let x = area.left() + i as f32 * (BOX.x + COLUMN_GAP) + BOX.x / 2.0;
                    painter.text(
                        egui::pos2(x, middle.center().y),
                        Align2::CENTER_CENTER,
                        tr(lang, "pc_none"),
                        egui::FontId::proportional(12.0),
                        weak,
                    );
                };
                if parents.is_empty() {
                    none(&painter, 0);
                }
                if children.is_empty() {
                    none(&painter, 2);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = ui.button(tr(lang, "pc_close")).clicked();
                    });
                });
            });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            close = true;
        }
        if let Some(id) = recenter {
            self.session.parents_children_center(id);
        } else if close || !open {
            self.session.parents_children_close();
        }
    }
}
