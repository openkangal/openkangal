// SPDX-License-Identifier: AGPL-3.0-or-later
//! Connect Curve in the shape of a base curve (docs/design/curve-laws.md):
//! the part of the base curve beside the gap, moved onto the two ends, and
//! at each end turned into the continuity it has there. Each turn is over at
//! the middle, so that the shape between stays the base curve's.

use super::connect::{ends_from, Joint};
use super::*;

/// The share of the connect an end's continuity takes.
const HALF: f64 = 0.5;

/// The base curve at the length `s`, seen running forwards or backwards
/// (`sense`): the place and its first three derivatives by a length `long`.
fn state(base: &Chain, s: f64, sense: f64, long: f64) -> [DVec3; 4] {
    let bend = |s: f64| {
        let (_, d1, d2) = base.at(s);
        let t = d1.normalize_or_zero();
        (d2 - t * d2.dot(t)) / d1.length_squared().max(1e-24)
    };
    let (p, d1, _) = base.at(s);
    // The rate the curvature changes at, from inside the base curve.
    let h = 1e-4 * base.length();
    let h = if s + 2.0 * h > base.length() { -h } else { h };
    let rate = (bend(s + h) * 4.0 - bend(s) * 3.0 - bend(s + 2.0 * h)) / (2.0 * h);
    [
        p,
        d1.normalize_or_zero() * (sense * long),
        bend(s) * long.powi(2),
        rate * (sense * long.powi(3)),
    ]
}

/// The curve from the joint `a` to the joint `b` in the shape of `base`.
pub(super) fn shaped(
    def: &ConnectCurve,
    base: &Chain,
    a: &Joint,
    b: &Joint,
) -> Result<Piece, Failure> {
    if !base.smooth() {
        return Err("err_connect_base_corner".into());
    }
    let (sa, sb) = (base.nearest(a.p), base.nearest(b.p));
    let long = (sb - sa).abs();
    if long <= 1e-6 * base.length() {
        return Err("err_connect_base_short".into());
    }
    let sense = (sb - sa).signum();
    // What the ends ask for less what the base curve has there, both run
    // out of the curve they join.
    let less = |j: &Joint, end: &ConnectEnd, s: f64, sense: f64| {
        let want = j.derivatives(end.tension * long);
        let has = state(base, s, sense, long);
        [0, 1, 2, 3].map(|k| want[k] - has[k])
    };
    let bezier = |points| {
        BsplineCurve::bezier(points, None).map_err(|e| Failure {
            key: "err_gsd_failed",
            detail: Some(Detail::raw(e.to_string())),
        })
    };
    let alone = |p: DVec3| [p, DVec3::ZERO, DVec3::ZERO, DVec3::ZERO];
    let (first, second) = (
        less(a, &def.first, sa, sense),
        less(b, &def.second, sb, -sense),
    );
    // Both ends moved to their places, no derivative changed.
    let moved = bezier(ends_from(&alone(first[0]), &alone(second[0])))?;
    // The turn at an end, over the half of the curve beside it.
    let turn = |less: &[DVec3; 4], end: &ConnectEnd| {
        let mut own = [DVec3::ZERO; 4];
        for (k, d) in own.iter_mut().enumerate().skip(1) {
            if k <= end.continuity.index() {
                *d = less[k] * HALF.powi(k as i32);
            }
        }
        bezier(ends_from(&own, &[DVec3::ZERO; 4]))
    };
    let (start, stop) = (turn(&first, &def.first)?, turn(&second, &def.second)?);
    let at = |x: f64| {
        let own = if x < HALF {
            start.eval(x / HALF)
        } else {
            stop.eval((1.0 - x) / HALF)
        };
        Some(base.at(sa + (sb - sa) * x).0 + moved.eval(x) + own)
    };
    let direction = |j: &Joint, end: &ConnectEnd, s: f64, sense: f64| {
        if end.continuity == Continuity::Point {
            Some(base.at(s).1.normalize_or_zero() * (sb - sa).signum())
        } else {
            Some(j.out * sense)
        }
    };
    let ends = [
        direction(a, &def.first, sa, 1.0),
        direction(b, &def.second, sb, -1.0),
    ];
    kangal_kernel::gsd_wire::fitted(&at, ends).map_err(|e| Failure {
        key: "err_gsd_failed",
        detail: Some(Detail::raw(e.to_string())),
    })
}
