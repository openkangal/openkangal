// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a line from a point touches a curve: circles in closed form,
//! ellipses as squeezed circles, splines by looking along them.

use super::{contains, tangent_points_from, EPS};
use crate::curve_offset::FreeCurve;
use glam::DVec2;
use kangal_kernel::profile::Curve2;

/// Steps per polynomial piece of a spline when looking for a sign change.
const STEPS: usize = 24;

/// The points of `curve` where a line from `p` touches it; empty for lines
/// and points, and for a curve no line from `p` touches. A point `p` on the
/// curve itself is not among them.
pub fn touching_points(p: DVec2, curve: &Curve2) -> Vec<DVec2> {
    let found = match *curve {
        Curve2::Circle { center, radius } => tangent_points_from(p, center, radius),
        Curve2::Arc { center, start, .. } => tangent_points_from(p, center, center.distance(start)),
        Curve2::Ellipse {
            center,
            major,
            minor,
            ..
        } => {
            let a = major.length();
            let Some(u) = major.try_normalize().filter(|_| minor > EPS) else {
                return Vec::new();
            };
            // Squeezed along its axes the ellipse is the unit circle, and
            // tangents stay tangents.
            let q = p - center;
            let q = DVec2::new(q.dot(u) / a, q.dot(u.perp()) / minor);
            tangent_points_from(q, DVec2::ZERO, 1.0)
                .into_iter()
                .map(|t| center + u * (t.x * a) + u.perp() * (t.y * minor))
                .collect()
        }
        Curve2::Spline { .. } => on_spline(p, curve),
        _ => Vec::new(),
    };
    found
        .into_iter()
        .filter(|t| t.distance(p) > EPS && contains(curve, *t))
        .collect()
}

/// The zeros of `(C(t) - p) x C'(t)` along a spline.
fn on_spline(p: DVec2, curve: &Curve2) -> Vec<DVec2> {
    let Some(free) = FreeCurve::of(curve) else {
        return Vec::new();
    };
    let turn = |t: f64| (free.point(t) - p).perp_dot(free.derivative(t));
    let [a, b] = free.domain();
    let at = free.samples(a, b, STEPS);
    let mut out: Vec<DVec2> = Vec::new();
    for w in at.windows(2) {
        let (mut lo, mut hi) = (w[0], w[1]);
        let (from, to) = (turn(lo), turn(hi));
        if from * to > 0.0 || (from == 0.0 && to == 0.0) {
            continue;
        }
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if turn(mid) * from > 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let q = free.point(0.5 * (lo + hi));
        if out.iter().all(|o| o.distance(q) > EPS) {
            out.push(q);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_touch_circles_and_ellipses() {
        let ring = Curve2::Circle {
            center: DVec2::ZERO,
            radius: 3.0,
        };
        let at = touching_points(DVec2::new(5.0, 0.0), &ring);
        assert_eq!(at.len(), 2);
        for t in at {
            assert!((t.x - 1.8).abs() < 1e-12 && (t.y.abs() - 2.4).abs() < 1e-12);
        }
        assert!(touching_points(DVec2::new(1.0, 0.0), &ring).is_empty());
        let oval = Curve2::Ellipse {
            center: DVec2::new(1.0, 2.0),
            major: DVec2::new(0.0, 6.0),
            minor: 2.0,
            arc: None,
        };
        let p = DVec2::new(9.0, 3.0);
        let at = touching_points(p, &oval);
        assert_eq!(at.len(), 2);
        for t in at {
            let d = t - DVec2::new(1.0, 2.0);
            // On it, and along the gradient's perpendicular.
            assert!(((d.x / 2.0).powi(2) + (d.y / 6.0).powi(2) - 1.0).abs() < 1e-12);
            let out = DVec2::new(d.x / 4.0, d.y / 36.0);
            assert!((t - p).normalize().dot(out.normalize()).abs() < 1e-12);
        }
    }
}
