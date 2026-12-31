// SPDX-License-Identifier: AGPL-3.0-or-later
//! Line terminators (ISO 129-1): arrows, oblique strokes and dots, and the
//! rule that turns arrows outside when they do not fit.

use super::{fill, line, unit, Style};
use glam::DVec2;
use kangal_kernel::draw2d::{Pen, Stroke};

/// How the end of a dimension or leader line is marked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ArrowKind {
    /// Two strokes (the ISO default for dimensions).
    #[default]
    Open,
    /// A filled triangle.
    Filled,
    /// A closed, unfilled triangle.
    Closed,
    /// A 45° stroke across the line.
    Oblique,
    /// A filled dot.
    Dot,
    /// No terminator.
    None,
}

/// The terminator with its tip at `tip`, its shaft running back along
/// `back` (from the tip into the line).
pub fn arrow(tip: DVec2, back: DVec2, kind: ArrowKind, style: &Style) -> Vec<Stroke> {
    let pen = style.thin;
    let b = unit(back);
    let half = style.arrow_angle / 2.0;
    let len = style.arrow_length;
    let side = len / half.cos();
    let w1 = tip + DVec2::from_angle(half).rotate(b) * side;
    let w2 = tip + DVec2::from_angle(-half).rotate(b) * side;
    match kind {
        ArrowKind::Open => vec![line(tip, w1, pen), line(tip, w2, pen)],
        ArrowKind::Closed => vec![super::polyline(vec![tip, w1, w2], true, pen)],
        ArrowKind::Filled => vec![fill(vec![tip, w1, w2], pen)],
        ArrowKind::Oblique => {
            // ISO 129-1: a short stroke at 45°, drawn through the end point.
            let d = DVec2::from_angle(std::f64::consts::FRAC_PI_4).rotate(b)
                * (style.oblique_length / 2.0);
            vec![line(
                tip - d,
                tip + d,
                Pen {
                    width: pen.width.max(0.35),
                    ..pen
                },
            )]
        }
        ArrowKind::Dot => vec![dot(tip, style.dot_diameter / 2.0, pen)],
        ArrowKind::None => Vec::new(),
    }
}

/// A filled disc, as a fine polygon (draw2d areas are polygons).
pub fn dot(center: DVec2, radius: f64, pen: Pen) -> Stroke {
    let n = 16;
    let pts = (0..n)
        .map(|i| center + DVec2::from_angle(std::f64::consts::TAU * i as f64 / n as f64) * radius)
        .collect();
    fill(pts, pen)
}

/// The room a terminator takes along its line.
pub fn arrow_room(kind: ArrowKind, style: &Style) -> f64 {
    match kind {
        ArrowKind::Open | ArrowKind::Filled | ArrowKind::Closed => style.arrow_length,
        ArrowKind::Dot => style.dot_diameter / 2.0,
        ArrowKind::Oblique | ArrowKind::None => 0.0,
    }
}

/// Whether two terminators fit inside a dimension line `length` long:
/// arrows need their own lengths and a little line between them. Obliques
/// and dots always fit (they never turn).
pub fn arrows_fit(length: f64, kind: ArrowKind, style: &Style) -> bool {
    let room = arrow_room(kind, style);
    room == 0.0 || length >= 2.0 * room + style.arrow_length
}

/// Where arrows go on a dimension line ("symbol reversal").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ArrowPlacement {
    /// Inside when they fit, outside otherwise.
    #[default]
    Auto,
    Inside,
    Outside,
}

impl ArrowPlacement {
    /// Whether arrows on a line `length` long end up outside.
    pub fn outside(self, length: f64, kind: ArrowKind, style: &Style) -> bool {
        match self {
            ArrowPlacement::Auto => !arrows_fit(length, kind, style),
            ArrowPlacement::Inside => false,
            ArrowPlacement::Outside => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::draw2d::Prim;

    #[test]
    fn open_arrow_has_two_strokes_meeting_at_the_tip() {
        let s = Style::default();
        let a = arrow(DVec2::ZERO, DVec2::X, ArrowKind::Open, &s);
        assert_eq!(a.len(), 2);
        for st in &a {
            let Prim::Line { a, b } = &st.prim else {
                panic!()
            };
            assert_eq!(*a, DVec2::ZERO);
            assert!((b.x - s.arrow_length).abs() < 1e-9);
        }
    }

    #[test]
    fn filled_arrow_is_an_area_and_dot_is_round() {
        let s = Style::default();
        let a = arrow(DVec2::ZERO, DVec2::Y, ArrowKind::Filled, &s);
        assert!(matches!(a[0].prim, Prim::Area { .. }));
        let d = arrow(DVec2::ZERO, DVec2::Y, ArrowKind::Dot, &s);
        let Prim::Area { loops, .. } = &d[0].prim else {
            panic!()
        };
        assert!(loops[0]
            .iter()
            .all(|p| (p.length() - s.dot_diameter / 2.0).abs() < 1e-9));
        assert!(arrow(DVec2::ZERO, DVec2::Y, ArrowKind::None, &s).is_empty());
    }

    #[test]
    fn arrows_turn_outside_on_short_lines() {
        let s = Style::default();
        assert!(ArrowPlacement::Auto.outside(3.0, ArrowKind::Open, &s));
        assert!(!ArrowPlacement::Auto.outside(30.0, ArrowKind::Open, &s));
        assert!(!ArrowPlacement::Auto.outside(1.0, ArrowKind::Oblique, &s));
        assert!(ArrowPlacement::Outside.outside(30.0, ArrowKind::Open, &s));
    }
}
