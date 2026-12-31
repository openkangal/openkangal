// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corners between straight legs whose bend grows evenly from nothing and goes
//! back to nothing (docs/design/surface-options.md §24): one curve of degree 5
//! that is symmetric about the corner.

use super::corner::{joined, ordered};
use super::GsdWireError;
use crate::bspline::BsplineCurve;
use crate::curve::Curve;
use crate::tol;
use crate::wireframe::Piece;
use glam::DVec3;
use std::sync::Arc;

/// Where the middle points lie, as a share of the way to the corner. The bend
/// then has one peak, in the middle, at every turn up to 120 degrees.
const INNER: f64 = 0.25;
/// The sharpest turn that was looked at, radians.
const SHARPEST: f64 = 125.0 * std::f64::consts::PI / 180.0;

/// The least radius of the corner of legs that turn by `turn`, for a corner that
/// begins 1 before their meeting point.
fn least_radius(turn: f64) -> f64 {
    let e = 0.5 * (1.0 - INNER);
    let (s, c) = (0.5 * turn).sin_cos();
    (5.0 * e + 6.0 * INNER).powi(2) * c * c / (38.4 * e * s)
}

/// How far before the corner of legs that turn by `turn` it begins.
pub fn setback(turn: f64, radius: f64) -> f64 {
    radius / least_radius(turn)
}

fn between(a: &Piece, b: &Piece, radius: f64) -> Result<Option<(f64, f64, Piece)>, GsdWireError> {
    let straight = |(c, _): &Piece| matches!(c, Curve::Line(_));
    if !(straight(a) && straight(b)) {
        return Err(GsdWireError::BadValue("legs"));
    }
    let (u, v) = (a.0.d1(a.1[1]), b.0.d1(b.1[0]));
    let at = a.0.eval(a.1[1]);
    let (from, to) = (u.normalize(), v.normalize());
    let turn = from.angle_between(to);
    if turn > SHARPEST {
        return Err(GsdWireError::BadValue("turn"));
    }
    let far = setback(turn, radius);
    // A leg may be used up, not more.
    let (s, t) = (a.1[1] - far / u.length(), b.1[0] + far / v.length());
    let slack = 10.0 * tol::LINEAR;
    if s < a.1[0] - slack || t > b.1[1] + slack {
        return Ok(None);
    }
    let shares = [1.0, 0.5 * (1.0 + INNER), INNER];
    let points: Vec<DVec3> = (shares.iter().map(|k| at - from * (far * k)))
        .chain(shares.iter().rev().map(|k| at + to * (far * k)))
        .collect();
    let curve = BsplineCurve::bezier(points, None).map_err(|e| GsdWireError::Fit(e.to_string()))?;
    let piece = (Curve::Bspline(Arc::new(curve)), [0.0, 1.0]);
    Ok(Some((s.max(a.1[0]), t.min(b.1[1]), piece)))
}

/// `pieces` with a soft corner at every sharp one; `radius` is the least radius
/// of each, 0 leaves it sharp. The legs beside a corner must be straight.
pub fn softened(
    pieces: &[Piece],
    radius: &dyn Fn(usize) -> f64,
) -> Result<Vec<Piece>, GsdWireError> {
    joined(pieces, radius, &between)
}

/// The soft corner of two straight curves that meet at an end.
pub fn soft_corner(
    a: &[Piece],
    b: &[Piece],
    radius: f64,
) -> Result<super::corner::Corner, GsdWireError> {
    let both: Vec<Piece> = a.iter().chain(b).cloned().collect();
    let run = ordered(&both)?;
    let count = ordered(a)?.len();
    let made = softened(&run, &|_| radius)?;
    // A curve of its own between the two: the only one that is no line.
    let k = (made.iter())
        .position(|(c, _)| !matches!(c, Curve::Line(_)))
        .ok_or(GsdWireError::NoResult)?;
    if run.len() != 2 || count != 1 {
        return Err(GsdWireError::BadValue("legs"));
    }
    let mut first = made;
    let second = first.split_off(k + 1);
    let arc = first.pop().ok_or(GsdWireError::NoResult)?;
    // In the order the curves were given.
    let own = |p: &Piece| {
        let ends = p.1.map(|t| p.0.eval(t));
        let (c, r) = &a[0];
        ends.iter()
            .all(|e| c.eval(c.project_in(*e, r[0], r[1])).distance(*e) < 1e-6)
    };
    let back = |pieces: Vec<Piece>| -> Vec<Piece> {
        pieces
            .iter()
            .rev()
            .map(|(c, r)| c.reversed_over(*r))
            .collect()
    };
    if first.first().is_some_and(own) || second.first().is_some_and(|p| !own(p)) {
        Ok(super::corner::Corner { arc, first, second })
    } else {
        let turned = arc.0.reversed_over(arc.1);
        Ok(super::corner::Corner {
            arc: turned,
            first: back(second),
            second: back(first),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Line;

    fn line(a: DVec3, b: DVec3) -> Piece {
        (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
    }

    #[test]
    fn a_soft_corner_has_its_least_radius_in_the_middle_and_none_at_the_ends() {
        for (degrees, share) in [(30.0f64, 2.851520), (90.0, 0.559333), (120.0, 0.228347)] {
            let turn = degrees.to_radians();
            assert!((least_radius(turn) - share).abs() < 1e-6);
            let to = DVec3::new(turn.cos(), turn.sin(), 0.0);
            let run = [
                line(DVec3::X * -90.0, DVec3::ZERO),
                line(DVec3::ZERO, to * 90.0),
            ];
            let made = softened(&run, &|_| 10.0).unwrap();
            assert_eq!(made.len(), 3);
            let (c, _) = &made[1];
            let bend = |t: f64| {
                let (v, w) = (c.d1(t), c.d2(t));
                v.cross(w).length() / v.length().powi(3)
            };
            assert!(bend(0.0) < 1e-9 && bend(1.0) < 1e-9);
            assert!((bend(0.5) - 0.1).abs() < 1e-9);
            for k in 0..=100 {
                assert!(bend(f64::from(k) / 100.0) <= 0.1 + 1e-9);
            }
        }
        // It needs 10 / 0.559 = 17.9 of each leg.
        let run = [
            line(DVec3::X * -17.0, DVec3::ZERO),
            line(DVec3::ZERO, DVec3::Y * 50.0),
        ];
        assert!(matches!(
            softened(&run, &|_| 10.0),
            Err(GsdWireError::ConcaveCorner { joint: 0 })
        ));
    }

    #[test]
    fn two_curves_keep_their_order() {
        let a = [line(DVec3::ZERO, DVec3::Y * 50.0)];
        let b = [line(DVec3::X * -50.0, DVec3::ZERO)];
        let made = soft_corner(&a, &b, 10.0).unwrap();
        let (c, r) = &made.first[0];
        assert!(c.eval(r[0]).distance(DVec3::Y * 50.0) < 1e-9);
        let (c, r) = &made.second[0];
        assert!(c.eval(r[1]).distance(DVec3::X * -50.0) < 1e-9);
    }
}
