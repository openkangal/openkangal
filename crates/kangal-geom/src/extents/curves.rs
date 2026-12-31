// SPDX-License-Identifier: AGPL-3.0-or-later
//! The farthest places of an edge between its ends.

use super::Search;
use crate::curve::Curve;
use crate::intersect::poly::golden_min;
use glam::DVec3;
use std::f64::consts::TAU;

/// The fewest pieces a curve is looked at in.
const LEAST: usize = 12;

/// A circle or an ellipse `center + axes[0] cos t + axes[1] sin t`.
pub(super) fn conic(s: &mut Search, center: DVec3, axes: [DVec3; 2], [t0, t1]: [f64; 2]) {
    for k in 0..s.dirs.len() {
        let d = s.dirs[k];
        let (a, b) = (axes[0].dot(d), axes[1].dot(d));
        let height = center.dot(d) + a.hypot(b);
        if s.adds(k, height) && t0 + (b.atan2(a) - t0).rem_euclid(TAU) <= t1 {
            s.best[k] = height;
        }
    }
}

/// Any other curve: the tops between points on it, a few to every knot span
/// or piece of its skeleton, each followed to the highest place around it.
pub(super) fn searched(s: &mut Search, curve: &Curve, range: [f64; 2]) {
    let ts = places(curve, range);
    let points: Vec<DVec3> = ts.iter().map(|t| curve.eval(*t)).collect();
    points.iter().for_each(|p| s.take(*p));
    let last = ts.len() - 1;
    for k in 0..s.dirs.len() {
        let d = s.dirs[k];
        let h: Vec<f64> = points.iter().map(|p| p.dot(d)).collect();
        for i in 0..=last {
            let (a, b) = (i.saturating_sub(1), (i + 1).min(last));
            if h[i] < h[a] || h[i] < h[b] {
                continue;
            }
            // A top between points stands no higher over them than they
            // differ around it.
            let around = &h[i.saturating_sub(2)..=(i + 2).min(last)];
            let lowest = around.iter().copied().fold(h[i], f64::min);
            if !s.adds(k, h[i] + (h[i] - lowest)) {
                continue;
            }
            let (_, down) = golden_min(|t| -curve.eval(t).dot(d), ts[a], ts[b], 70);
            s.best[k] = s.best[k].max(-down);
        }
    }
}

/// Parameters over `range`, at least [`LEAST`] pieces.
fn places(curve: &Curve, [t0, t1]: [f64; 2]) -> Vec<f64> {
    let (breaks, each) = match curve {
        Curve::Spline(c) => (c.curve.breaks_in(t0, t1), c.curve.degree() + 1),
        Curve::Bspline(c) => (c.breaks_in(t0, t1), c.degree() + 1),
        Curve::Intersection(m) => {
            let length = m.range()[1];
            let rounds = match m.is_closed() && length > 0.0 {
                true => (t0 / length).floor() as i64..=(t1 / length).floor() as i64,
                false => 0..=0,
            };
            let own = rounds.flat_map(|r| m.params.iter().map(move |t| t + r as f64 * length));
            let mut all = vec![t0];
            all.extend(own.filter(|t| *t > t0 && *t < t1));
            all.push(t1);
            (all, 1)
        }
        _ => (vec![t0, t1], 1),
    };
    let spans = breaks.len().saturating_sub(1).max(1);
    let each = each.max(LEAST.div_ceil(spans));
    let mut out = vec![t0];
    for w in breaks.windows(2).filter(|w| w[1] > w[0]) {
        out.extend((1..=each).map(|j| w[0] + (w[1] - w[0]) * j as f64 / each as f64));
    }
    out
}
