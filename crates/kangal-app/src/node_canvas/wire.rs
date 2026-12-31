// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the wires of a canvas are drawn; which way they go is in `route/`.

use eframe::egui::{self, epaint::CubicBezierShape, pos2, vec2, Color32, Pos2, Rect, Stroke, Vec2};

/// The shape of the data a wire carries, drawn in its style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WireShape {
    /// One value: a plain line.
    Item,
    /// One list: a double line.
    List,
    /// Several branches: a dashed line.
    Tree,
}

impl WireShape {
    pub fn of(count: usize, branches: usize) -> WireShape {
        if branches > 1 {
            WireShape::Tree
        } else if count > 1 {
            WireShape::List
        } else {
            WireShape::Item
        }
    }
}

/// Does the line through `points` pass within `reach` of `p`?
pub(crate) fn is_near_line(points: &[Pos2], p: Pos2, reach: f32) -> bool {
    // Most lines are nowhere near.
    let around = Rect::from_points(points).expand(reach);
    around.contains(p)
        && points.windows(2).any(|part| {
            let along = part[1] - part[0];
            let share = ((p - part[0]).dot(along) / along.length_sq().max(1e-6)).clamp(0.0, 1.0);
            (part[0] + along * share).distance(p) <= reach
        })
}

/// The wire being dragged from an output at `a` to an input at `b`; it lies
/// over the boxes until it is let go.
pub(crate) fn paint_loose_wire(painter: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke) {
    let dx = ((b.x - a.x).abs() * 0.5).max(40.0);
    let points = [a, a + vec2(dx, 0.0), b - vec2(dx, 0.0), b];
    let curve = CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, stroke);
    painter.add(curve);
}

/// The line `points` beside itself by `by`.
fn beside(points: &[Pos2], by: f32) -> Vec<Pos2> {
    let last = points.len().saturating_sub(1);
    let across = |n: usize| {
        let d = (points[(n + 1).min(last)] - points[n.saturating_sub(1)]).normalized();
        vec2(-d.y, d.x) * by
    };
    (0..points.len()).map(|n| points[n] + across(n)).collect()
}

/// A wire along `points` in the style of the data it carries.
pub(crate) fn paint_wire(
    painter: &egui::Painter,
    points: &[Pos2],
    stroke: Stroke,
    shape: WireShape,
) {
    match shape {
        WireShape::Item => {
            painter.add(egui::Shape::line(points.to_vec(), stroke));
        }
        WireShape::List => {
            let w = stroke.width.max(1.0);
            let thin = Stroke::new(w * 0.7, stroke.color);
            for side in [-w, w] {
                painter.add(egui::Shape::line(beside(points, side), thin));
            }
        }
        WireShape::Tree => {
            painter.extend(crate::dashes::shapes(points, &[8.0, 5.0], stroke));
        }
    }
}

/// A way along `points` that is no wire: a row of dots.
pub(crate) fn paint_dots(painter: &egui::Painter, points: &[Pos2], width: f32, colour: Color32) {
    let radius = (0.6 * width).max(1.0);
    painter.extend(egui::Shape::dotted_line(
        points,
        colour,
        6.0 * radius,
        radius,
    ));
}

fn paint_tip(painter: &egui::Painter, tip: Pos2, along: Vec2, size: f32, colour: Color32) {
    let back = tip - along * size;
    let side = vec2(-along.y, along.x) * size * 0.55;
    let points = vec![tip, back + side, back - side];
    painter.add(egui::Shape::convex_polygon(points, colour, Stroke::NONE));
}

/// The arrow at the input a wire goes to; its tip is `short` of the end.
pub(crate) fn paint_arrow(
    painter: &egui::Painter,
    points: &[Pos2],
    short: f32,
    size: f32,
    colour: Color32,
) {
    if let Some(end) = points.last() {
        let tip = pos2(end.x - short, end.y);
        paint_tip(painter, tip, vec2(1.0, 0.0), size, colour);
    }
}

/// The middle of the longest piece of a wire that runs back, to the left.
fn way_back(points: &[Pos2]) -> Option<Pos2> {
    let back = points.windows(2).filter(|p| p[1].x < p[0].x - 1.0);
    let longest = back.max_by(|a, b| (a[0].x - a[1].x).total_cmp(&(b[0].x - b[1].x)))?;
    Some(longest[0].lerp(longest[1], 0.5))
}

/// An arrow on a wire that runs back: there the eye expects the other way.
pub(crate) fn paint_way_back(painter: &egui::Painter, points: &[Pos2], size: f32, colour: Color32) {
    if let Some(middle) = way_back(points) {
        let tip = middle - vec2(0.5 * size, 0.0);
        paint_tip(painter, tip, vec2(-1.0, 0.0), size, colour);
    }
}

/// The dot where a trunk splits.
pub(crate) fn paint_split(painter: &egui::Painter, at: Pos2, width: f32, colour: Color32) {
    painter.circle_filled(at, (1.7 * width).max(2.5), colour);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_wire_that_runs_back_has_an_arrow_on_its_way() {
        let there = [
            pos2(0.0, 0.0),
            pos2(50.0, 0.0),
            pos2(50.0, 40.0),
            pos2(90.0, 40.0),
        ];
        assert_eq!(way_back(&there), None);
        let round = [
            pos2(0.0, 0.0),
            pos2(9.0, 0.0),
            pos2(9.0, -40.0),
            pos2(-91.0, -40.0),
        ];
        assert_eq!(way_back(&round), Some(pos2(-41.0, -40.0)));
    }

    #[test]
    fn a_double_line_keeps_its_two_lines_apart() {
        let bend = [pos2(0.0, 0.0), pos2(50.0, 0.0), pos2(50.0, 40.0)];
        let (a, b) = (beside(&bend, -2.0), beside(&bend, 2.0));
        assert!(a.iter().zip(&b).all(|(a, b)| a.distance(*b) > 3.9));
    }
}
