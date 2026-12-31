// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a curve on a B-spline surface crosses the knot lines of the surface.
//! Between them everything taken from the surface along the curve (its normal,
//! its curvature) runs smoothly; at them a derivative may jump. Integrals over
//! faces are cut there, and fits of curves laid off a surface
//! (docs/design/gsd-offset-extrapolate-blend.md §1).

use super::BsplineSurface;
use glam::DVec2;

/// The knots of direction `dir` of `b` inside `[lo, hi]` (repeated over every
/// period a periodic direction spans), each span cut into `split` pieces,
/// with `lo` and `hi` themselves.
pub(crate) fn bspline_breaks(
    b: &BsplineSurface,
    dir: usize,
    lo: f64,
    hi: f64,
    split: usize,
) -> Vec<f64> {
    let knots = b.breaks(dir);
    let mut cuts = vec![lo];
    let push = |k: f64, cuts: &mut Vec<f64>| {
        if k > lo && k < hi {
            cuts.push(k);
        }
    };
    match b.period(dir) {
        Some(p) => {
            let first = ((lo - knots[0]) / p).floor() as i64;
            let last = ((hi - knots[0]) / p).ceil() as i64;
            for n in first..=last {
                for &k in &knots[..knots.len() - 1] {
                    push(k + n as f64 * p, &mut cuts);
                }
            }
        }
        None => knots.iter().for_each(|&k| push(k, &mut cuts)),
    }
    cuts.push(hi);
    cuts.sort_by(f64::total_cmp);
    cuts.windows(2)
        .flat_map(|w| (0..split).map(move |k| w[0] + (w[1] - w[0]) * k as f64 / split as f64))
        .chain(std::iter::once(hi))
        .collect()
}

/// The parameters in `(ta, tb)` where an edge crosses a knot line of `b`,
/// found between bounds on `uv_at` (the face parameters at a curve parameter)
/// for every knot strictly between the parameters `ua` and `ub` of the ends.
/// A line crossed twice inside the segment is not seen (segments are short).
pub fn knot_crossings(
    b: &BsplineSurface,
    ta: f64,
    tb: f64,
    ua: DVec2,
    ub: DVec2,
    uv_at: impl Fn(f64) -> DVec2,
) -> Vec<f64> {
    let mut out = Vec::new();
    for dir in 0..2 {
        let (a, z) = (ua[dir], ub[dir]);
        let (lo, hi) = (a.min(z), a.max(z));
        let cuts = bspline_breaks(b, dir, lo, hi, 1);
        for &k in &cuts[1..cuts.len() - 1] {
            let past = |t: f64| (uv_at(t)[dir] - k) * (z - a).signum();
            let small = 1e-14 * (z - a).abs();
            let (mut l, mut r) = (ta, tb);
            let (mut fl, mut fr) = (-(k - a).abs(), (z - k).abs());
            for step in 0..60 {
                // False position; every third step halves.
                let f = if step % 3 == 2 { 0.5 } else { fl / (fl - fr) };
                let m = l + (r - l) * f.clamp(0.01, 0.99);
                let fm = past(m);
                if fm > 0.0 {
                    (r, fr) = (m, fm);
                } else {
                    (l, fl) = (m, fm);
                }
                if fm.abs() <= small {
                    (l, r) = (m, m);
                }
                if (r - l).abs() <= 1e-13 * (tb - ta).abs() {
                    break;
                }
            }
            out.push(0.5 * (l + r));
        }
    }
    out.sort_by(f64::total_cmp);
    out.retain(|&t| t > ta.min(tb) && t < ta.max(tb));
    if tb < ta {
        out.reverse();
    }
    out.dedup_by(|x, y| (*x - *y).abs() <= 1e-12 * (tb - ta).abs());
    out
}
