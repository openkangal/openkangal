// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points along a curve as close together as they have to be to be seen as
//! the curve (docs/design/view-display.md §7, "Curves").
//!
//! A curve is cut in halves until no chord stands further off than asked,
//! but only where it is looked at: a small arc of a large circle, zoomed in
//! as far as one likes, costs a few points and never the whole circle.

use crate::curve::Curve;
use crate::profile::Curve2;
use crate::{sweep, tol, CIRCLE_SEGMENTS};
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// Halvings of one piece at the most.
const DEPTH: u32 = 24;

/// Whether the box from the first to the second corner is looked at.
pub type Seen<'a> = &'a dyn Fn(DVec3, DVec3) -> bool;

/// Everything is looked at.
pub fn everywhere(_: DVec3, _: DVec3) -> bool {
    true
}

struct Follow<'a> {
    at: &'a dyn Fn(f64) -> DVec3,
    sag: f64,
    seen: Seen<'a>,
    out: Vec<DVec3>,
}

impl Follow<'_> {
    /// The points after `a` up to `b`.
    fn piece(&mut self, [ta, tb]: [f64; 2], a: DVec3, b: DVec3, depth: u32) {
        let t = 0.5 * (ta + tb);
        let m = (self.at)(t);
        let ab = b - a;
        let on = match ab.length_squared() {
            l if l > 0.0 => ((m - a).dot(ab) / l).clamp(0.0, 1.0),
            _ => 0.0,
        };
        let off = m.distance(a + ab * on);
        // A value that is no number ends the piece as well.
        let further = off > self.sag && depth > 0;
        // The curve bulges no further than its middle, nearly: the pieces
        // begin at a few degrees of turn.
        let slack = DVec3::splat(off);
        let (lo, hi) = (a.min(b).min(m) - slack, a.max(b).max(m) + slack);
        if further && (self.seen)(lo, hi) {
            self.piece([ta, t], a, m, depth - 1);
            self.piece([t, tb], m, b, depth - 1);
        } else {
            self.out.push(b);
        }
    }
}

/// Points of `at` from the first of `params` to the last, all of them
/// included, such that no chord stands more than `sag` off where `seen`.
/// Between two parameters the curve has to turn little (a few degrees).
pub fn follow(params: &[f64], at: &dyn Fn(f64) -> DVec3, sag: f64, seen: Seen) -> Vec<DVec3> {
    follow_halving(params, at, sag, seen, DEPTH)
}

/// [`follow`] with no piece between two parameters cut in halves more often
/// than `halvings`: for a curve that need not be smooth.
pub fn follow_halving(
    params: &[f64],
    at: &dyn Fn(f64) -> DVec3,
    sag: f64,
    seen: Seen,
    halvings: u32,
) -> Vec<DVec3> {
    let Some(&first) = params.first() else {
        return Vec::new();
    };
    let mut a = at(first);
    let mut f = Follow {
        at,
        sag: sag.max(tol::LINEAR),
        seen,
        out: vec![a],
    };
    for w in params.windows(2) {
        let b = at(w[1]);
        f.piece([w[0], w[1]], a, b, halvings);
        a = b;
    }
    f.out
}

/// `n` equal steps from `t0` to `t1`.
fn even(t0: f64, t1: f64, n: usize) -> Vec<f64> {
    (0..=n)
        .map(|k| t0 + (t1 - t0) * k as f64 / n as f64)
        .collect()
}

/// So many steps that none turns by more than one segment.
fn turns(span: f64) -> usize {
    ((span.abs() / TAU * CIRCLE_SEGMENTS as f64).ceil() as usize).max(1)
}

impl Curve {
    /// Points along the curve from `t0` to `t1`, no chord more than `sag`
    /// off it where it is `seen`.
    pub fn followed(&self, [t0, t1]: [f64; 2], sag: f64, seen: Seen) -> Vec<DVec3> {
        let params = match self {
            Curve::Line(_) => return vec![self.eval(t0), self.eval(t1)],
            Curve::Circle(_) | Curve::Ellipse(_) => even(t0, t1, turns(t1 - t0)),
            Curve::Spline(s) => s.sample_params(t0, t1, CIRCLE_SEGMENTS),
            Curve::Bspline(b) => sweep::sample_params(b, t0, t1, CIRCLE_SEGMENTS),
            Curve::Intersection(_) => even(t0, t1, CIRCLE_SEGMENTS),
        };
        follow(&params, &|t| self.eval(t), sag, seen)
    }
}

impl Curve2 {
    /// [`Curve2::polyline`] with no chord more than `sag` off the exact
    /// curve where it is `seen` (its box in the plane).
    pub fn followed(&self, sag: f64, seen: &dyn Fn(DVec2, DVec2) -> bool) -> Vec<DVec2> {
        let flat = |lo: DVec3, hi: DVec3| seen(lo.truncate(), hi.truncate());
        let along = |params: &[f64], at: &dyn Fn(f64) -> DVec2| -> Vec<DVec2> {
            let points = follow(params, &|t| at(t).extend(0.0), sag, &flat);
            points.into_iter().map(DVec3::truncate).collect()
        };
        match self {
            Curve2::Line { .. } | Curve2::Point { .. } => self.polyline(),
            Curve2::Circle { center, radius } => along(&even(0.0, TAU, CIRCLE_SEGMENTS), &|t| {
                *center + DVec2::from_angle(t) * *radius
            }),
            Curve2::Arc { center, start, end } => {
                let sweep = crate::profile::arc_sweep(*center, *start, *end);
                let from = *start - *center;
                let mut points = along(&even(0.0, sweep, turns(sweep)), &|t| {
                    *center + DVec2::from_angle(t).rotate(from)
                });
                // The end is the point that was drawn.
                if let Some(last) = points.last_mut() {
                    *last = *end;
                }
                points
            }
            Curve2::Spline { .. } | Curve2::Ellipse { .. } => match self.exact_curve() {
                Some(c) => {
                    let [a, b] = c.domain();
                    let params = crate::spline::sample_params(&c, a, b, CIRCLE_SEGMENTS);
                    along(&params, &|t| c.eval(t))
                }
                None => self.polyline(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: fn(DVec2, DVec2) -> bool = |_, _| true;

    /// The largest distance of the middles of the chords from the circle.
    fn off(points: &[DVec2], center: DVec2, radius: f64) -> f64 {
        points
            .windows(2)
            .map(|w| (((w[0] + w[1]) / 2.0).distance(center) - radius).abs())
            .fold(0.0, f64::max)
    }

    #[test]
    fn a_circle_is_followed_as_closely_as_asked() {
        let center = DVec2::new(3.0, -2.0);
        let circle = Curve2::Circle {
            center,
            radius: 50.0,
        };
        for sag in [1.0, 0.01, 1e-4] {
            let p = circle.followed(sag, &ALL);
            assert!(off(&p, center, 50.0) <= sag);
            assert!(p[0].distance(p[p.len() - 1]) < 1e-9);
        }
    }

    #[test]
    fn a_place_zoomed_in_far_costs_a_few_points() {
        let circle = Curve2::Circle {
            center: DVec2::ZERO,
            radius: 1000.0,
        };
        // A window of a hundredth of a millimetre about a point of it.
        let about = DVec2::from_angle(1.0) * 1000.0;
        let half = DVec2::splat(0.005);
        let window = (about - half, about + half);
        let seen = |lo: DVec2, hi: DVec2| hi.cmpge(window.0).all() && lo.cmple(window.1).all();
        let p = circle.followed(1e-6, &seen);
        assert!(p.len() < 200, "{}", p.len());
        let near: Vec<DVec2> = (p.iter().copied())
            .filter(|q| q.distance(about) < 0.02)
            .collect();
        assert!(!near.is_empty());
        for w in p
            .windows(2)
            .filter(|w| seen(w[0].min(w[1]), w[0].max(w[1])))
        {
            let middle = (w[0] + w[1]) / 2.0;
            assert!((middle.length() - 1000.0).abs() <= 1e-6 + 1e-9);
        }
    }

    #[test]
    fn a_spline_and_an_arc_keep_their_ends() {
        let points = vec![
            DVec2::ZERO,
            DVec2::new(10.0, 5.0),
            DVec2::new(20.0, -5.0),
            DVec2::new(30.0, 0.0),
        ];
        let spline = Curve2::Spline {
            points: points.clone(),
            closed: false,
            start_tangent: None,
            end_tangent: None,
            shape: Default::default(),
        };
        let p = spline.followed(1e-3, &ALL);
        assert!(p[0].distance(points[0]) < 1e-9);
        assert!(p[p.len() - 1].distance(points[3]) < 1e-9);
        assert!(p.len() > spline.polyline().len());
        // Against the exact curve, between the points as well.
        let exact = spline.spline_curve().unwrap();
        for w in p.windows(2) {
            let middle = (w[0] + w[1]) / 2.0;
            let (_, on) = exact.closest(middle);
            assert!(on.distance(middle) <= 1.2e-3);
        }
        let (start, end) = (DVec2::new(5.0, 0.0), DVec2::new(0.0, 5.0));
        let arc = Curve2::Arc {
            center: DVec2::ZERO,
            start,
            end,
        };
        let p = arc.followed(1e-3, &ALL);
        assert_eq!((p[0], p[p.len() - 1]), (start, end));
    }
}
