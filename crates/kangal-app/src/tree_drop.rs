// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dragging a row of the tree onto another one: a line shows where it goes
//! and a note beside the cursor what happens. The session does it
//! (`Session::drop_in_tree`).

use super::App;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use kangal_core::doc::FeatureId;

/// A press moves this far before it is a drag, points.
const FAR: f32 = 6.0;

/// A row on its way.
pub(super) struct TreeDrag {
    id: FeatureId,
    from: Pos2,
    /// The row under the cursor in this frame.
    onto: Option<(FeatureId, Rect)>,
}

impl App {
    /// The row of `id` was drawn: a press on it may start a drag, and a drag
    /// may be over it.
    pub(super) fn tree_drag_row(&mut self, resp: &egui::Response, id: FeatureId) {
        // With the block editor open a drag carries the feature to it.
        if self.artisan_canvas.is_open() {
            self.tree_drag = None;
            return;
        }
        let (pressed, at) = resp
            .ctx
            .input(|i| (i.pointer.primary_pressed(), i.pointer.latest_pos()));
        let Some(at) = at.filter(|p| resp.rect.contains(*p) && resp.contains_pointer()) else {
            return;
        };
        if pressed && self.session.can_drag_in_tree(id) {
            self.tree_drag = Some(TreeDrag {
                id,
                from: at,
                onto: None,
            });
        } else if let Some(d) = &mut self.tree_drag {
            d.onto = Some((id, resp.rect)).filter(|o| o.0 != d.id);
        }
    }

    /// After the rows were drawn: shows where the drag goes, or ends it.
    pub(super) fn tree_drag_ends(&mut self, ui: &egui::Ui) {
        let Some(mut drag) = self.tree_drag.take() else {
            return;
        };
        let (at, down, copy, stop) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_down(),
                i.modifiers.command,
                i.key_pressed(egui::Key::Escape),
            )
        });
        if stop {
            return;
        }
        let far = at.filter(|p| p.distance(drag.from) > FAR);
        let target = drag.onto.take();
        if !down {
            if let (Some(_), Some((onto, _))) = (far, target) {
                self.session.drop_in_tree(drag.id, onto, copy);
            }
            return;
        }
        if let (Some(p), Some((onto, rect))) = (far, target) {
            let said = self.session.tree_drop_text(drag.id, onto, copy);
            let v = ui.visuals();
            let (color, ink, text) = match said {
                Ok(text) => (v.selection.bg_fill, crate::ink::on_selection(v), text),
                Err(why) => (Color32::from_rgb(150, 50, 45), Color32::WHITE, why),
            };
            let name = egui::Id::unique("tree_drag");
            let layer = egui::LayerId::new(egui::Order::Tooltip, name);
            let painter = ui.ctx().layer_painter(layer);
            if copy {
                let line = Stroke::new(1.5, color);
                painter.rect_stroke(rect, 3.0, line, egui::StrokeKind::Outside);
            } else {
                painter.hline(rect.x_range(), rect.bottom(), Stroke::new(2.0, color));
            }
            let font = egui::FontId::proportional(13.0);
            let galley = painter.layout(text, font, ink, 320.0);
            let at = p + egui::vec2(14.0, 8.0);
            let back = Rect::from_min_size(at, galley.size()).expand(5.0);
            painter.rect_filled(back, 4.0, color);
            painter.galley(at, galley, ink);
        }
        self.tree_drag = Some(drag);
    }
}
