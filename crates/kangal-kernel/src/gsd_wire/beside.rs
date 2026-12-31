// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an arc or a circle of a plane touches: a curve, or a point it goes
//! through, and the places a distance beside it, where the centres lie. Used
//! by the corners ([`super::corner`]) and the touching circles
//! ([`super::touching`]).

use crate::geom::Plane;
use crate::wireframe::Piece;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// Steps of a curve when the centres are looked for.
pub(super) const STEPS: usize = 96;

/// Something touched, seen in a plane.
#[derive(Clone, Copy)]
pub(super) enum Element<'a> {
    /// A point: its parameter is the direction it is seen in, an angle.
    Point(DVec2),
    Curve {
        piece: &'a Piece,
        plane: &'a Plane,
    },
}

impl<'a> Element<'a> {
    pub fn curve(piece: &'a Piece, plane: &'a Plane) -> Element<'a> {
        Element::Curve { piece, plane }
    }

    pub fn at(&self, t: f64) -> DVec2 {
        match self {
            Element::Point(p) => *p,
            Element::Curve { piece, plane } => plane.project(piece.0.eval(t)),
        }
    }

    /// The first two derivatives of a curve in the plane.
    fn slopes(piece: &Piece, plane: &Plane, t: f64) -> [DVec2; 2] {
        let flat = |v: DVec3| DVec2::new(v.dot(plane.x), v.dot(plane.y));
        [flat(piece.0.d1(t)), flat(piece.0.d2(t))]
    }

    /// The unit direction the centres lie in: left of a curve, the way a
    /// point is seen in.
    pub fn normal(&self, t: f64) -> Option<DVec2> {
        match self {
            Element::Point(_) => Some(DVec2::from_angle(t)),
            Element::Curve { piece, plane } => {
                let d = Element::slopes(piece, plane, t)[0];
                Some(d.perp() / Some(d.length()).filter(|l| *l > 1e-12)?)
            }
        }
    }

    /// The point `side` beside the element (to a curve's left when positive)
    /// and how it moves with the parameter.
    pub fn beside(&self, t: f64, side: f64) -> Option<(DVec2, DVec2)> {
        match self {
            Element::Point(p) => {
                let n = DVec2::from_angle(t);
                Some((*p + n * side, n.perp() * side))
            }
            Element::Curve { piece, plane } => {
                let [d1, d2] = Element::slopes(piece, plane, t);
                let l = Some(d1.length()).filter(|l| *l > 1e-12)?;
                let bend = d1.perp_dot(d2) / (l * l * l);
                let at = self.at(t) + d1.perp() / l * side;
                Some((at, d1 * (1.0 - side * bend)))
            }
        }
    }

    /// Place `k` of [`STEPS`] along the element.
    pub fn step(&self, k: usize) -> f64 {
        let [a, b] = match self {
            Element::Point(_) => [0.0, TAU],
            Element::Curve { piece, .. } => piece.1,
        };
        a + (b - a) * k as f64 / STEPS as f64
    }

    /// Does the parameter lie on the element (within rounding)?
    pub fn holds(&self, t: f64) -> bool {
        match self {
            Element::Point(_) => true,
            Element::Curve { piece, .. } => {
                let [a, b] = piece.1;
                let slack = 1e-7 * (b - a).abs();
                t >= a.min(b) - slack && t <= a.max(b) + slack
            }
        }
    }
}

/// Where an arc of `radius` touches both elements: the parameters and the
/// centre.
pub(super) fn touches(fa: &Element, fb: &Element, radius: f64) -> Vec<(f64, f64, DVec2)> {
    let mut out: Vec<(f64, f64, DVec2)> = Vec::new();
    for (sa, sb) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let line = |f: &Element, side: f64| -> Vec<Option<DVec2>> {
            (0..=STEPS)
                .map(|k| f.beside(f.step(k), side * radius).map(|x| x.0))
                .collect()
        };
        let (la, lb) = (line(fa, sa), line(fb, sb));
        for i in 0..STEPS {
            let (Some(p), Some(q)) = (la[i], la[i + 1]) else {
                continue;
            };
            for j in 0..STEPS {
                let (Some(u), Some(v)) = (lb[j], lb[j + 1]) else {
                    continue;
                };
                let (d, e) = (q - p, v - u);
                let det = d.perp_dot(e);
                if det.abs() <= 1e-14 * d.length() * e.length() {
                    continue;
                }
                let x = (u - p).perp_dot(e) / det;
                let y = (u - p).perp_dot(d) / det;
                let near = -0.05..=1.05;
                if !near.contains(&x) || !near.contains(&y) {
                    continue;
                }
                let start = (
                    fa.step(i) + (fa.step(i + 1) - fa.step(i)) * x,
                    fb.step(j) + (fb.step(j + 1) - fb.step(j)) * y,
                );
                if let Some((s, t, c)) = meet(fa, fb, [sa * radius, sb * radius], start) {
                    let known = out.iter().any(|o| o.2.distance(c) <= 1e-6);
                    if !known && fa.holds(s) && fb.holds(t) {
                        out.push((s, t, c));
                    }
                }
            }
        }
    }
    out
}

/// Where the curves `sides` beside the two elements cross, by Newton's
/// method from `start`.
fn meet(
    fa: &Element,
    fb: &Element,
    sides: [f64; 2],
    (mut s, mut t): (f64, f64),
) -> Option<(f64, f64, DVec2)> {
    for _ in 0..30 {
        let (o1, m1) = fa.beside(s, sides[0])?;
        let (o2, m2) = fb.beside(t, sides[1])?;
        let gap = o2 - o1;
        if gap.length() <= 1e-10 {
            return Some((s, t, o1));
        }
        let det = m1.perp_dot(m2);
        if det.abs() <= 1e-300 {
            return None;
        }
        s += gap.perp_dot(m2) / det;
        t += gap.perp_dot(m1) / det;
    }
    None
}
