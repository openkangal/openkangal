// SPDX-License-Identifier: AGPL-3.0-or-later
//! The small arrow of what opens: to the right closed, down open. Painted, as
//! the font has no glyph for it.

use eframe::egui::{vec2, Color32, Painter, Pos2, Shape, Stroke};

pub(super) fn paint(painter: &Painter, c: Pos2, right: bool, color: Color32) {
    let corners = match right {
        true => [vec2(-2.0, -4.0), vec2(2.5, 0.0), vec2(-2.0, 4.0)],
        false => [vec2(-4.0, -2.0), vec2(4.0, -2.0), vec2(0.0, 2.5)],
    };
    let points = corners.iter().map(|v| c + *v).collect();
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}
