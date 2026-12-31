// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an offset chain runs along, and where two such rails cross
//! (docs/design/spline.md, "Offset").

use super::point_at;
use crate::curve_offset::FreeCurve;
use glam::DVec2;
use kangal_kernel::profile::Curve2;
use std::f64::consts::TAU;

/// What the offset of one link runs along.
pub(super) enum Rail {
    /// A line (through `a` and `b`) or a circle.
    Plain(Curve2),
    /// The offset `d` to the left of a free curve's own direction.
    Free { source: FreeCurve, d: f64 },
}

impl Rail {
    /// Parameter samples near `at`, reaching `reach` from it along a line.
    fn samples(&self, at: DVec2, reach: f64) -> Vec<f64> {
        match self {
            Rail::Plain(Curve2::Line { a, b }) => {
                let t = (at - *a).dot((*b - *a).normalize_or_zero());
                (0..=64)
                    .map(|i| t + reach * (i as f64 / 32.0 - 1.0))
                    .collect()
            }
            Rail::Plain(_) => (0..=256).map(|i| TAU * i as f64 / 256.0).collect(),
            Rail::Free { source, .. } => {
                let [a, b] = source.domain();
                let ext = (b - a) / 4.0;
                let mut ts = source.samples(a, b, 32);
                ts.extend((1..=16).map(|i| a - ext * i as f64 / 16.0));
                ts.extend((1..=16).map(|i| b + ext * i as f64 / 16.0));
                ts.sort_by(f64::total_cmp);
                ts
            }
        }
    }

    pub(super) fn point(&self, t: f64) -> DVec2 {
        match self {
            Rail::Plain(Curve2::Line { a, b }) => *a + (*b - *a).normalize_or_zero() * t,
            Rail::Plain(Curve2::Circle { center, radius }) => {
                *center + DVec2::from_angle(t) * *radius
            }
            Rail::Plain(c) => point_at(c, t),
            Rail::Free { source, d } => source.offset_point(t, *d),
        }
    }
}

/// Where two rails cross, when at least one is a free curve's offset: the
/// crossings of their polylines, refined by Newton on both parameters.
pub(super) fn rail_crossings(a: &Rail, b: &Rail, at: DVec2, reach: f64) -> Vec<DVec2> {
    let line = |r: &Rail| {
        let ts = r.samples(at, reach);
        let ps: Vec<DVec2> = ts.iter().map(|&t| r.point(t)).collect();
        (ts, ps)
    };
    let ((ta, pa), (tb, pb)) = (line(a), line(b));
    let mut out = Vec::new();
    for i in 1..pa.len() {
        for j in 1..pb.len() {
            let (u, v) = (pa[i] - pa[i - 1], pb[j] - pb[j - 1]);
            let den = u.perp_dot(v);
            if den.abs() < 1.0e-14 {
                continue;
            }
            let w = pb[j - 1] - pa[i - 1];
            let (x, y) = (w.perp_dot(v) / den, w.perp_dot(u) / den);
            if !(-1.0e-6..=1.000_001).contains(&x) || !(-1.0e-6..=1.000_001).contains(&y) {
                continue;
            }
            let mut s = ta[i - 1] + (ta[i] - ta[i - 1]) * x;
            let mut t = tb[j - 1] + (tb[j] - tb[j - 1]) * y;
            for _ in 0..30 {
                let gap = a.point(s) - b.point(t);
                let h = 1.0e-7;
                let ds = (a.point(s + h) - a.point(s - h)) / (2.0 * h);
                let dt = (b.point(t + h) - b.point(t - h)) / (2.0 * h);
                let den = ds.perp_dot(dt);
                if gap.length() < 1.0e-12 || den.abs() < 1.0e-14 {
                    break;
                }
                // gap + ds·Δs − dt·Δt = 0.
                s -= gap.perp_dot(dt) / den;
                t -= gap.perp_dot(ds) / den;
            }
            let p = a.point(s);
            if p.distance(b.point(t)) < 1.0e-7 {
                out.push(p);
            }
        }
    }
    out
}
