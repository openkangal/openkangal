// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawn strokes as plain chains of points, letters included, so that a note
//! can lie in any plane of space.

use glam::DVec2;
use kangal_kernel::draw2d::{Anchor, Prim, Stroke};
use kangal_sketch::text_outline::{line, OWN_FONT};
use std::f64::consts::TAU;

/// Points of a full circle.
const ROUND: usize = 32;

/// A chain of points; a closed one repeats its first.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub points: Vec<DVec2>,
    /// The area inside is filled.
    pub filled: bool,
}

/// The first letter of `text` the program has no form for.
pub fn letters_missing(text: &str) -> Option<char> {
    let known = |c: &char| line(OWN_FONT, c.encode_utf8(&mut [0; 4]), 1.0, 0.0).is_ok();
    text.chars().filter(|c| *c != '\n').find(|c| !known(c))
}

fn arc(center: DVec2, radius: f64, start: f64, sweep: f64) -> Vec<DVec2> {
    let n = ((ROUND as f64 * sweep / TAU).ceil() as usize).max(2);
    (0..=n)
        .map(|i| center + DVec2::from_angle(start + sweep * i as f64 / n as f64) * radius)
        .collect()
}

fn text(at: DVec2, height: f64, angle: f64, anchor: Anchor, text: &str) -> Vec<Vec<DVec2>> {
    let set = |t: &str| line(OWN_FONT, t, height, 0.0);
    let made = set(text).or_else(|_| {
        // A letter without a form is a question mark.
        let known: String = text
            .chars()
            .map(|c| letters_missing(&c.to_string()).map_or(c, |_| '?'))
            .collect();
        set(&known)
    });
    let Ok(made) = made else {
        return Vec::new();
    };
    let start = match anchor {
        Anchor::BottomLeft => DVec2::ZERO,
        Anchor::BottomCenter => DVec2::new(-made.width / 2.0, 0.0),
        Anchor::Center => DVec2::new(-made.width / 2.0, -height / 2.0),
        Anchor::TopLeft => DVec2::new(0.0, -height),
    };
    let turn = DVec2::from_angle(angle);
    let place = |p: DVec2| at + turn.rotate(p + start);
    let of = |o: &kangal_sketch::text_outline::Outline| {
        let points = o.iter().flat_map(|c| c.polyline());
        points.map(place).collect()
    };
    made.outlines.iter().map(of).collect()
}

/// `strokes` as chains of points.
pub fn outlines(strokes: &[Stroke]) -> Vec<Outline> {
    let mut out = Vec::new();
    let mut add = |points: Vec<DVec2>, filled| {
        if points.len() > 1 {
            out.push(Outline { points, filled });
        }
    };
    let closed = |points: &[DVec2]| {
        let mut points = points.to_vec();
        points.extend(points.first().copied());
        points
    };
    for s in strokes {
        match &s.prim {
            Prim::Line { a, b } => add(vec![*a, *b], false),
            Prim::Arc {
                center,
                radius,
                start,
                end,
            } => {
                let sweep = (end - start).rem_euclid(TAU);
                add(arc(*center, *radius, *start, sweep), false);
            }
            Prim::Circle { center, radius } => add(arc(*center, *radius, 0.0, TAU), false),
            Prim::Polyline { points, closed: c } => match c {
                true => add(closed(points), false),
                false => add(points.clone(), false),
            },
            Prim::Text {
                at,
                height,
                angle,
                anchor,
                text: said,
            } => {
                for l in text(*at, *height, *angle, *anchor, said) {
                    add(l, false);
                }
            }
            Prim::Area { loops, pattern } => {
                for l in loops {
                    add(closed(l), pattern.is_none());
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::draw2d::Pen;

    #[test]
    fn letters_are_as_tall_as_asked_for_and_stand_where_they_should() {
        let stroke = |anchor| Stroke {
            prim: Prim::Text {
                at: DVec2::new(10.0, 5.0),
                height: 3.0,
                angle: 0.0,
                anchor,
                text: "H".into(),
            },
            pen: Pen::default(),
        };
        let top = |anchor| {
            let all = outlines(&[stroke(anchor)]);
            let ys = all.iter().flat_map(|o| &o.points).map(|p| p.y);
            ys.fold(f64::MIN, f64::max)
        };
        assert!((top(Anchor::BottomLeft) - 8.0).abs() < 1e-6);
        assert!((top(Anchor::Center) - 6.5).abs() < 1e-6);
        assert!((top(Anchor::TopLeft) - 5.0).abs() < 1e-6);
        assert_eq!(letters_missing("\u{d8}25 \u{b1}0.1"), None);
        assert_eq!(letters_missing("a\u{4e2d}"), Some('\u{4e2d}'));
    }
}
