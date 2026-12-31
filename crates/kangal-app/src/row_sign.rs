// SPDX-License-Identifier: AGPL-3.0-or-later
//! Draws the signs before the rows of a list (`RowSign`).

use crate::tree_icons::{failed_text, warned_text};
use eframe::egui::{self, vec2, Color32, Pos2, Sense, Shape, Stroke, Ui};
use kangal_core::command::RowSign;

const SIDE: f32 = 14.0;
const GOOD: Color32 = Color32::from_rgb(90, 185, 100);
const BEST: Color32 = Color32::from_rgb(235, 170, 50);

/// The sign, or as much empty room, so that all rows begin at one line.
pub(crate) fn row_sign(ui: &mut Ui, sign: Option<RowSign>) {
    let (rect, resp) = ui.allocate_exact_size(vec2(SIDE, SIDE), Sense::hover());
    let Some(sign) = sign else { return };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, sign.key()));
    let dark = ui.visuals().dark_mode;
    let (painter, c, r) = (ui.painter(), rect.center(), SIDE * 0.4);
    let lines = |points: &[[f32; 2]], colour: Color32| {
        let at = points.iter().map(|[x, y]| c + vec2(*x, *y) * r);
        let line: Vec<Pos2> = at.collect();
        painter.add(Shape::line(line, Stroke::new(1.8, colour)));
    };
    const TICK: [[f32; 2]; 3] = [[-0.9, 0.0], [-0.25, 0.7], [0.9, -0.7]];
    match sign {
        RowSign::Chosen => lines(&TICK, ui.visuals().text_color()),
        RowSign::Good => lines(&TICK, crate::ink::line(GOOD, ui.visuals())),
        RowSign::Warning => {
            let colour = warned_text(dark);
            lines(&[[0.0, -1.0], [-1.0, 0.8], [1.0, 0.8], [0.0, -1.0]], colour);
            lines(&[[0.0, -0.3], [0.0, 0.25]], colour);
            painter.circle_filled(c + vec2(0.0, 0.55 * r), 0.9, colour);
        }
        RowSign::Bad => {
            let colour = failed_text(dark);
            lines(&[[-0.7, -0.7], [0.7, 0.7]], colour);
            lines(&[[-0.7, 0.7], [0.7, -0.7]], colour);
        }
        RowSign::Best => {
            // Five points outside and five inside.
            let point = |i: usize| {
                let angle = std::f32::consts::PI * (i as f32 / 5.0 - 0.5);
                let far = if i % 2 == 0 { 1.1 } else { 0.45 };
                [far * angle.cos(), far * angle.sin()]
            };
            let star: Vec<[f32; 2]> = (0..=10).map(point).collect();
            lines(&star, crate::ink::line(BEST, ui.visuals()));
        }
    }
}
