// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lengths along a curve.

use crate::curve::Curve;
use crate::intersect::MarchedCurve;

/// Gauss-Legendre nodes and weights on `[-1, 1]` (five points).
const GAUSS: [(f64, f64); 5] = [
    (0.0, 0.568_888_888_888_888_9),
    (-0.538_469_310_105_683, 0.478_628_670_499_366_5),
    (0.538_469_310_105_683, 0.478_628_670_499_366_5),
    (-0.906_179_845_938_664, 0.236_926_885_056_189_1),
    (0.906_179_845_938_664, 0.236_926_885_056_189_1),
];
/// The same, three points.
const THREE: [(f64, f64); 3] = [
    (0.0, 8.0 / 9.0),
    (-0.774_596_669_241_483_4, 5.0 / 9.0),
    (0.774_596_669_241_483_4, 5.0 / 9.0),
];
/// Spans of the length integral.
const SPANS: usize = 64;

/// The way over `[a, b]` by the points `rule`.
fn way(curve: &Curve, a: f64, b: f64, rule: &[(f64, f64)]) -> f64 {
    let (mid, half) = (0.5 * (a + b), 0.5 * (b - a));
    let at = |x: f64| curve.speed(mid + half * x);
    rule.iter().map(|(x, w)| w * at(*x)).sum::<f64>() * half
}

/// The length of the curve over `[t0, t1]`.
pub fn length(curve: &Curve, t0: f64, t1: f64) -> f64 {
    match curve {
        Curve::Line(l) => l.dir.length() * (t1 - t0),
        Curve::Circle(c) => c.radius * (t1 - t0),
        // Its parameter runs along the chords between its points: the speed has
        // a corner at each of them, and only between two is it smooth.
        Curve::Intersection(m) if t1 > t0 => {
            let ends = corners(m, t0, t1);
            ends.windows(2)
                .map(|w| way(curve, w[0], w[1], &THREE))
                .sum()
        }
        _ => {
            let h = (t1 - t0) / SPANS as f64;
            let from = |k: usize| t0 + h * k as f64;
            (0..SPANS)
                .map(|k| way(curve, from(k), from(k + 1), &GAUSS))
                .sum()
        }
    }
}

/// `t0`, the parameters of the points of `m` after it, and `t1`; round a closed
/// curve as often as the range goes.
fn corners(m: &MarchedCurve, t0: f64, t1: f64) -> Vec<f64> {
    let round = m.range()[1];
    let mut out = vec![t0];
    let turns = match m.is_closed() && round > 0.0 {
        true => (t0 / round).floor() as i64..=(t1 / round).floor() as i64,
        false => 0..=0,
    };
    for turn in turns {
        let at = m.params.iter().map(|p| p + round * turn as f64);
        out.extend(at.filter(|t| *t > t0 && *t < t1));
    }
    out.push(t1);
    out
}

/// The parameter at length `s` along the curve from `t0` (within
/// `[t0, t1]`).
pub fn at_length(curve: &Curve, t0: f64, t1: f64, s: f64) -> f64 {
    let total = length(curve, t0, t1);
    if s <= 0.0 {
        return t0;
    }
    if s >= total {
        return t1;
    }
    // Only the way from `a` on is measured, half of it every time.
    let (mut a, mut b, mut left) = (t0, t1, s);
    for _ in 0..60 {
        let m = 0.5 * (a + b);
        let part = length(curve, a, m);
        if part < left {
            (a, left) = (m, left - part);
        } else {
            b = m;
        }
    }
    0.5 * (a + b)
}
