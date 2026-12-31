// SPDX-License-Identifier: AGPL-3.0-or-later
//! The grid of a canvas.

use super::Camera;
use eframe::egui::{self, Color32, Rect, Stroke};

/// Grid step in graph units; every fifth line is darker.
const GRID: f32 = 20.0;

/// The grid behind the nodes.
pub(crate) fn paint_grid(painter: &egui::Painter, rect: Rect, cam: &Camera, line: Color32) {
    let step = GRID * cam.zoom;
    if step < 6.0 {
        return;
    }
    let first = cam.to_graph(rect.min);
    let start_x = (first.x / GRID).floor() as i64;
    let start_y = (first.y / GRID).floor() as i64;
    let nx = (rect.width() / step) as i64 + 2;
    let ny = (rect.height() / step) as i64 + 2;
    let faint = line.gamma_multiply(0.45);
    for i in 0..nx {
        let k = start_x + i;
        let x = cam.to_screen(egui::pos2(k as f32 * GRID, 0.0)).x;
        let c = if k % 5 == 0 { line } else { faint };
        painter.line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            Stroke::new(1.0, c),
        );
    }
    for j in 0..ny {
        let k = start_y + j;
        let y = cam.to_screen(egui::pos2(0.0, k as f32 * GRID)).y;
        let c = if k % 5 == 0 { line } else { faint };
        painter.line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            Stroke::new(1.0, c),
        );
    }
}
