// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a cam lifts over its angle (docs/design/motion.md, "Cams"). A table becomes a line whose slope and
//! bend have no jumps, for the slope is the speed of the follower and the bend
//! its acceleration.

use crate::{Law, MotionError};
use std::f64::consts::TAU;

/// A line through `points` (angle, lift) with one turn after the other. The
/// first and the last are a turn apart and lift alike.
pub fn lift(points: &[[f64; 2]]) -> Result<Law, MotionError> {
    let bad = |why: &str| Err(MotionError::BadValue(format!("a table of lifts {why}")));
    let n = points.len().saturating_sub(1);
    if n < 3 || points.iter().flatten().any(|v| !v.is_finite()) {
        return bad("with fewer than four points");
    }
    if points.windows(2).any(|w| w[1][0] <= w[0][0]) {
        return bad("whose angles do not rise");
    }
    let (first, last) = (points[0], points[n]);
    if (last[0] - first[0] - TAU).abs() > 1e-6 {
        return bad("that does not go once around");
    }
    let most = points
        .iter()
        .map(|p| p[1].abs())
        .fold(0.0, kangal_field::larger);
    if (last[1] - first[1]).abs() > 1e-9 * most {
        return bad("that does not end where it begins");
    }
    let bends = bends(points);
    let points = points.to_vec();
    Ok(Law::new(move |angle| {
        let at = points[0][0] + (angle - points[0][0]).rem_euclid(TAU);
        let i = points.partition_point(|p| p[0] <= at).clamp(1, n);
        let [a, b] = [points[i - 1], points[i]];
        let long = b[0] - a[0];
        let (u, v) = ((b[0] - at) / long, (at - a[0]) / long);
        let (c, d) = (bends[i - 1], bends[i % n]);
        let cubes = (u.powi(3) - u) * c + (v.powi(3) - v) * d;
        let slopes = (3.0 * v * v - 1.0) * d - (3.0 * u * u - 1.0) * c;
        [
            u * a[1] + v * b[1] + cubes * long * long / 6.0,
            (b[1] - a[1]) / long + slopes * long / 6.0,
            u * c + v * d,
        ]
    }))
}

/// The second change at each point but the last, which is the first again.
pub(crate) fn bends(points: &[[f64; 2]]) -> Vec<f64> {
    let n = points.len() - 1;
    let long = |i: usize| points[i % n + 1][0] - points[i % n][0];
    let slope = |i: usize| (points[i % n + 1][1] - points[i % n][1]) / long(i);
    let before = |i: usize| (i + n - 1) % n;
    let middle: Vec<f64> = (0..n).map(|i| 2.0 * (long(before(i)) + long(i))).collect();
    let asked: Vec<f64> = (0..n)
        .map(|i| 6.0 * (slope(i) - slope(before(i))))
        .collect();
    // The ring of equations: without the two corners it is a band; they come
    // back by a second solution (Sherman and Morrison 1950).
    let corner = long(n - 1);
    let turn = -middle[0];
    let mut band = middle;
    band[0] -= turn;
    band[n - 1] -= corner * corner / turn;
    let solve = |rhs: &[f64]| -> Vec<f64> {
        let mut pivots = band.clone();
        let mut out = rhs.to_vec();
        for i in 1..n {
            let by = long(i - 1) / pivots[i - 1];
            pivots[i] -= by * long(i - 1);
            out[i] -= by * out[i - 1];
        }
        out[n - 1] /= pivots[n - 1];
        for i in (0..n - 1).rev() {
            out[i] = (out[i] - long(i) * out[i + 1]) / pivots[i];
        }
        out
    };
    let mut ends = vec![0.0; n];
    (ends[0], ends[n - 1]) = (turn, corner);
    let (x, z) = (solve(&asked), solve(&ends));
    let part = |v: &[f64]| v[0] + corner / turn * v[n - 1];
    let by = part(&x) / (1.0 + part(&z));
    x.iter().zip(&z).map(|(x, z)| x - by * z).collect()
}

/// What the shape of a cam says of its follower: a roller on a cam whose
/// follower goes straight to its axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CamShape {
    /// The largest angle between the push and the way of the follower.
    pub leans: f64,
    pub leans_at: f64,
    /// The smallest radius of the cam where it bulges; not above 0: the
    /// roller would cut into it.
    pub sharpest: f64,
}

/// Places at which a cam is looked at.
const LOOKS: usize = 3600;

/// `base`: from the axis to the middle of the roller at a lift of 0;
/// `roller`: its radius.
pub fn cam_shape(lift: &Law, base: f64, roller: f64) -> CamShape {
    shape(lift, base, roller, 0.0)
}

/// The same with a follower whose way runs `beside` the axis; `base`: how far
/// up the middle of the roller is at a lift of 0.
pub(crate) fn shape(lift: &Law, base: f64, roller: f64, beside: f64) -> CamShape {
    let mut out = CamShape {
        leans: 0.0,
        leans_at: 0.0,
        sharpest: f64::INFINITY,
    };
    for i in 0..LOOKS {
        let angle = TAU * i as f64 / LOOKS as f64;
        let [s, slope, bend] = lift.at(angle);
        let r = base + s;
        let across = slope - beside;
        let leans = (across / r).atan();
        if leans.abs() > out.leans.abs() {
            (out.leans, out.leans_at) = (leans, angle);
        }
        // One over the radius of the way of the middle of the roller.
        let bent = (r * (r - bend) + across * (across + slope)) / r.hypot(across).powi(3);
        if bent > 0.0 {
            out.sharpest = out.sharpest.min(1.0 / bent - roller);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// Rise by 10 over 120 degrees, back in the same way, then a stop.
    fn cycloid(angle: f64) -> [f64; 3] {
        let be = 2.0 * PI / 3.0;
        let up = |y: f64| {
            [
                10.0 * (y - (TAU * y).sin() / TAU),
                10.0 / be * (1.0 - (TAU * y).cos()),
                TAU * 10.0 / (be * be) * (TAU * y).sin(),
            ]
        };
        match angle / be {
            y if y < 1.0 => up(y),
            y if y < 2.0 => {
                let [s, v, a] = up(2.0 - y);
                [s, -v, a]
            }
            _ => [0.0; 3],
        }
    }

    #[test]
    fn a_table_gives_the_speed_and_the_acceleration_of_its_line() {
        let points: Vec<[f64; 2]> = (0..=180)
            .map(|i| TAU * f64::from(i) / 180.0)
            .map(|a| [a, cycloid(a)[0]])
            .collect();
        let law = lift(&points).unwrap();
        let most = TAU * 10.0 / (2.0 * PI / 3.0f64).powi(2);
        for i in 0..1000 {
            let angle = TAU * (f64::from(i) + 0.3) / 1000.0;
            let (got, want) = (law.at(angle + 3.0 * TAU), cycloid(angle));
            assert!((got[0] - want[0]).abs() < 1e-3, "{angle}: {got:?}");
            assert!((got[1] - want[1]).abs() < 1e-2, "{angle}: {got:?}");
            assert!((got[2] - want[2]).abs() < 0.05 * most, "{angle}: {got:?}");
        }
        assert!(lift(&points[..100]).is_err());
        assert!(lift(&[[0.0, 0.0], [1.0, 1.0], [1.0, 2.0], [TAU, 0.0]]).is_err());
    }

    /// Radius 40 to the middle of the roller of 8: 12.0395 degrees at 57.288,
    /// and nowhere sharper than 29.816 mm.
    #[test]
    fn the_shape_of_a_cam_is_that_of_its_lift() {
        let shape = cam_shape(&Law::new(cycloid), 40.0, 8.0);
        assert!((shape.leans.abs().to_degrees() - 12.0395).abs() < 1e-3);
        let at = shape.leans_at.to_degrees();
        assert!(
            (at - 57.288).abs() < 0.11 || (at - 182.712).abs() < 0.11,
            "{at}"
        );
        assert!((shape.sharpest - 29.816).abs() < 1e-2, "{}", shape.sharpest);
    }
}
