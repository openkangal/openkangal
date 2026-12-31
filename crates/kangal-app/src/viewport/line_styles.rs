// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines with a thickness and a type of their own, of sketches and curves
//! (docs/design/graphic-properties.md): the same for both ways of drawing.

use super::overlays::dashed_chain;
use super::paint_gpu::push_line;
use super::*;
use kangal_core::graphics::LineLook;

/// Dashes of `line_type` in model units, `px` being one pixel.
pub(super) fn pattern(line_type: LineType, px: f64) -> Option<[f64; 4]> {
    match line_type {
        LineType::Solid => None,
        LineType::Dashed => Some([8.0 * px, 4.0 * px, 8.0 * px, 4.0 * px]),
        LineType::Dotted => Some([1.5 * px, 3.0 * px, 1.5 * px, 3.0 * px]),
    }
}

/// `segments` cut into the dashes of `line_type`.
pub(super) fn pieces(segments: Vec<[DVec3; 2]>, line_type: LineType, px: f64) -> Vec<[DVec3; 2]> {
    match pattern(line_type, px) {
        None => segments,
        Some(p) => dashed_chain(&segments, &p),
    }
}

/// The colour given to a line, else `other`.
pub(super) fn color(look: &LineLook, other: Color32) -> Color32 {
    (look.color).map_or(other, |[r, g, b]| Color32::from_rgb(r, g, b))
}

/// The width of the painter's line.
pub(super) fn stroke_width(width: LineWidth) -> f32 {
    match width {
        LineWidth::Thin => 0.8,
        LineWidth::Medium => 1.4,
        LineWidth::Thick => 3.0,
    }
}

/// Is the line drawn with dashes or a thickness, which follow the zoom?
pub(super) fn follows_zoom(look: &LineLook) -> bool {
    look.width != LineWidth::Medium || look.line_type != LineType::Solid
}

impl Viewport {
    /// Lines of the GPU path, a pixel wide: thin is fainter, thick is three
    /// copies a pixel apart.
    pub(super) fn push_weighted(
        &self,
        lines: &mut Vec<gpu::LineVertex>,
        pieces: &[[DVec3; 2]],
        width: LineWidth,
        color: Color32,
    ) {
        let color = match width {
            LineWidth::Thin => color.gamma_multiply(0.55),
            _ => color,
        };
        let px = 1.0 / self.cam.scale;
        let copies = [DVec3::ZERO, DVec3::X * px, DVec3::Y * px];
        let count = if width == LineWidth::Thick { 3 } else { 1 };
        let turn = self.cam.rot.inverse();
        for off in &copies[..count] {
            let off = turn * *off;
            for [p, q] in pieces {
                push_line(lines, *p + off, *q + off, color);
            }
        }
    }
}
