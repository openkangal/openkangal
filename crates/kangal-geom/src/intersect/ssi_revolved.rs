// SPDX-License-Identifier: AGPL-3.0-or-later
//! A swept fillet that is an arc turned about an axis against a surface of
//! revolution about the same axis: circles, in closed form
//! (docs/design/intersections.md §5, docs/design/shell.md §1.5).

use super::ssi_analytic::coaxial;
use super::{signed_distance, IsectCurve, IsectGeom};
use crate::bspline::BsplineCurve;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;

/// The curves of `a` and `b` when one is a revolved sweep and the other a
/// surface of revolution about its axis (another such sweep, or a plane
/// across the axis); `None` for every other pair.
pub(super) fn coaxial_sweep(a: &Surface, b: &Surface) -> Option<Vec<IsectCurve>> {
    let sweeps = [a, b].map(|s| match s {
        Surface::Sweep(x) => Some(x.revolved().is_some()),
        _ => None,
    });
    if sweeps == [None, None] || sweeps.contains(&Some(false)) {
        return None;
    }
    if let (Surface::Sweep(x), Surface::Sweep(y)) = (a, b) {
        // Arcs of one circle: the same surface in part.
        let (p, q) = (&x.revolved()?.torus, &y.revolved()?.torus);
        if (p.minor - q.minor).abs() <= tol::LINEAR
            && (p.major - q.major).abs() <= tol::LINEAR
            && p.frame.origin.distance(q.frame.origin) <= tol::LINEAR
        {
            return None;
        }
    }
    let found = coaxial(a, b)?;
    // The closed form is of the whole tube; the sweep covers an arc of it.
    let on_arcs = |c: &IsectCurve| {
        let IsectGeom::Exact { curve, range } = &c.geom else {
            return false;
        };
        let p = curve.eval(range[0]);
        [a, b].iter().all(|s| {
            !matches!(s, Surface::Sweep(_)) || signed_distance(s, p).abs() <= 2.0 * tol::LINEAR
        })
    };
    Some(found.curves.into_iter().filter(on_arcs).collect())
}

/// Whether the curve clearly passes the closed form of a revolved sweep by
/// on all of `[t0, t1]`: an interval is clear when its middle is farther
/// from the tube than the curve can run in half the interval. `false` when
/// it meets the tube or that takes more than some thousand points. The
/// boundary rows of a round run beside its offset at the wall's thickness
/// (shell.md §1.5); the search for contacts would follow them span by span.
pub(super) fn passes_by(c: &BsplineCurve, [t0, t1]: [f64; 2], s: &Surface) -> bool {
    let Surface::Sweep(x) = s else {
        return false;
    };
    let Some(r) = x.revolved() else {
        return false;
    };
    if c.is_rational() {
        return false;
    }
    let (p, knots, points) = (c.degree(), c.knots(), c.points());
    let speed = (1..points.len())
        .map(|i| {
            let span = knots[i + p] - knots[i];
            if span > 0.0 {
                p as f64 * points[i].distance(points[i - 1]) / span
            } else {
                0.0
            }
        })
        .fold(0.0, f64::max);
    let t = &r.torus;
    let off = |p: DVec3| {
        let l = t.frame.to_local(p);
        ((l.x.hypot(l.y) - t.major).hypot(l.z) - t.minor).abs()
    };
    let mut left = 4000;
    let mut open = vec![[t0, t1]];
    while let Some([a, b]) = open.pop() {
        let m = 0.5 * (a + b);
        let gap = off(c.eval(m)) - 0.5 * speed * (b - a);
        if gap > 10.0 * tol::LINEAR {
            continue;
        }
        left -= 1;
        // Not a number ends here too.
        if left == 0 || !(b - a > 1e-6 * (t1 - t0)) {
            return false;
        }
        open.extend([[a, m], [m, b]]);
    }
    true
}
