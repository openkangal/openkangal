// SPDX-License-Identifier: AGPL-3.0-or-later
//! A rim in the colour of the ground round the letters of the tree where it is
//! written on the view (docs/design/interface-customize.md, "Tree").
//!
//! Decision: a rim, and not a text that changes its colour with what is
//! behind it. The model runs behind the names in any brightness, often behind
//! half of one, and names of two colours seem to mean two things.

use eframe::egui::layers::ShapeIdx;
use eframe::egui::{Color32, Shape, Ui, Vec2};

/// How far the rim goes, in points, and how dense it is.
const WIDTH: f32 = 1.0;
const DENSITY: f32 = 0.55;

/// Where the shapes of a layer stood before something was written.
pub(super) struct Before(ShapeIdx);

impl Before {
    pub fn now(ui: &Ui) -> Before {
        let layer = ui.layer_id();
        Before(ui.ctx().graphics_mut(|g| g.entry(layer).next_idx()))
    }

    /// Puts a rim behind every text written since.
    pub fn rim(self, ui: &Ui, dark: bool) {
        let ground = if dark { Color32::BLACK } else { Color32::WHITE };
        let ground = ground.gamma_multiply(DENSITY);
        let layer = ui.layer_id();
        ui.ctx().graphics_mut(|g| {
            let list = g.entry(layer);
            for k in self.0 .0..list.next_idx().0 {
                list.mutate_shape(ShapeIdx(k), |clipped| rimmed(&mut clipped.shape, ground));
            }
        });
    }
}

fn rimmed(shape: &mut Shape, ground: Color32) {
    match shape {
        Shape::Vec(all) => all.iter_mut().for_each(|s| rimmed(s, ground)),
        Shape::Text(text) => {
            let beside = [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)];
            let mut all: Vec<Shape> = beside
                .map(|(x, y)| {
                    let mut rim = text.clone().with_override_text_color(ground);
                    rim.pos += WIDTH * Vec2::new(x, y);
                    Shape::Text(rim)
                })
                .to_vec();
            all.push(Shape::Text(text.clone()));
            *shape = Shape::Vec(all);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, FontId, Pos2};

    #[test]
    fn the_letters_lie_on_their_rim() {
        let ctx = egui::Context::default();
        let mut texts = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let before = Before::now(ui);
            let font = FontId::proportional(14.0);
            let written = ui
                .painter()
                .layout_no_wrap("rotor".into(), font, Color32::WHITE);
            ui.painter().galley(Pos2::ZERO, written, Color32::WHITE);
            before.rim(ui, true);
            let layer = ui.layer_id();
            texts = ui.ctx().graphics_mut(|g| {
                let last = g.entry(layer).all_entries().last().map(|c| c.shape.clone());
                match last {
                    Some(Shape::Vec(all)) => all,
                    _ => Vec::new(),
                }
            });
        });
        output.textures_delta.clear();
        assert_eq!(texts.len(), 5);
        let rim = |s: &Shape| matches!(s, Shape::Text(t) if t.override_text_color.is_some());
        assert!(texts[..4].iter().all(rim) && !rim(&texts[4]));
    }
}
