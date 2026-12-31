// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icon of a plugin's command: strokes in the unit square, x to the
//! right and y down, as those of the built-in commands.

use kangal_core::registry::icon::{IconPoint, Ink, Stroke};
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Mark {
    #[serde(flatten)]
    pub shape: Shape,
    /// In the colour of what the command acts on.
    #[serde(default)]
    pub accent: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Line(Vec<IconPoint>),
    /// A line back to its start.
    Closed(Vec<IconPoint>),
    /// Centre and radius.
    Circle(f32, f32, f32),
    Dot(f32, f32, f32),
    Arrow(IconPoint, IconPoint),
}

/// A piece in a frame, for a command without an icon.
const PIECE: &[Stroke] = &[
    Stroke::Closed(
        Ink::Plain,
        &[(0.15, 0.3), (0.7, 0.3), (0.7, 0.85), (0.15, 0.85)],
    ),
    Stroke::Circle(Ink::Accent, (0.7, 0.3), 0.15),
];

pub(crate) fn strokes(marks: &[Mark]) -> &'static [Stroke] {
    if marks.is_empty() {
        return PIECE;
    }
    let strokes: Vec<Stroke> = marks.iter().map(stroke).collect();
    Box::leak(strokes.into_boxed_slice())
}

fn stroke(mark: &Mark) -> Stroke {
    let ink = if mark.accent { Ink::Accent } else { Ink::Plain };
    let points = |p: &[IconPoint]| -> &'static [IconPoint] {
        let p: Vec<IconPoint> = p.iter().map(|p| (within(p.0), within(p.1))).collect();
        Box::leak(p.into_boxed_slice())
    };
    let at = |x: f32, y: f32| (within(x), within(y));
    match &mark.shape {
        Shape::Line(p) => Stroke::Line(ink, points(p)),
        Shape::Closed(p) => Stroke::Closed(ink, points(p)),
        Shape::Circle(x, y, r) => Stroke::Circle(ink, at(*x, *y), within(*r)),
        Shape::Dot(x, y, r) => Stroke::Dot(ink, at(*x, *y), within(*r)),
        Shape::Arrow(a, b) => Stroke::Arrow(ink, at(a.0, a.1), at(b.0, b.1)),
    }
}

/// No icon draws over its neighbours.
fn within(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
