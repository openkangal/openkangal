// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two arcs that join two ends smoothly (Bolton 1975): from `p1` along the
//! unit vector `t1`, into each other, and into `p2`, passed along `t2`.
//!
//! The first arc touches the way out of `p1` over the length `d`, the second
//! the way into `p2` over the same length (their ratio is free; 1 keeps the
//! two alike). With `v = p2 - p1` and `t = t1 + t2` the points `p1 + d t1` and
//! `p2 - d t2` have to lie `2 d` apart, so
//! `2 (1 - t1.t2) d² + 2 (v.t) d - v.v = 0`; the arcs meet half way between.

use super::connect::arc_from;
use crate::sketch::SketchEntity;
use glam::DVec2;

/// An arc as a sketch holds it, and whether it is travelled backwards.
type Travelled = (SketchEntity, bool);

pub(super) enum Biarc {
    One(Travelled),
    Two(Travelled, Travelled),
}

/// A radius this many times the distance of the ends is no arc any more.
const FLATTEST: f64 = 1.0e4;
/// The sine of the angle one arc may be off the second direction by.
const SAME: f64 = 1.0e-9;

/// The arcs from `ends[0]` to `ends[1]`; `None` where they would be straight,
/// or so flat that their centres lie out of sight.
pub(super) fn join(ends: [DVec2; 2], along: [DVec2; 2]) -> Option<Biarc> {
    let ([p1, p2], [t1, t2]) = (ends, along);
    let v = p2 - p1;
    // The arc that leaves along t1 arrives along t1 mirrored about v.
    let arrives = v * (2.0 * t1.dot(v) / v.length_squared()) - t1;
    if arrives.perp_dot(t2).abs() <= SAME && arrives.dot(t2) > 0.0 {
        return Some(Biarc::One(round(p1, t1, p2, v)?));
    }
    let middle = middle(v, t1, t2).map(|m| p1 + m)?;
    let first = round(p1, t1, middle, v)?;
    // The second from its far end, against the way it is travelled.
    let (arc, reversed) = round(p2, -t2, middle, v)?;
    Some(Biarc::Two(first, (arc, !reversed)))
}

/// Where the two arcs meet, from `p1`.
fn middle(v: DVec2, t1: DVec2, t2: DVec2) -> Option<DVec2> {
    let (square, along) = (v.length_squared(), v.dot(t1 + t2));
    let turn = 2.0 * (1.0 - t1.dot(t2));
    // Ends that run the same way: the arcs mirror each other.
    if turn <= 1.0e-12 {
        return Some(0.5 * v);
    }
    // Of the quadratic the root that is a length, written so that nearly
    // parallel ends lose no digits.
    let root = (along * along + turn * square).sqrt();
    let d = if along >= 0.0 {
        square / (along + root)
    } else {
        (root - along) / turn
    };
    d.is_finite().then(|| 0.5 * (v + (t1 - t2) * d))
}

fn round(from: DVec2, t: DVec2, to: DVec2, v: DVec2) -> Option<Travelled> {
    let made = arc_from(from, t, to)?;
    match &made.0 {
        SketchEntity::Arc { center, .. } if center.distance(from) <= FLATTEST * v.length() => {
            Some(made)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom2;

    /// The directions an arc leaves its start and reaches its end in, as it is
    /// travelled, and these ends.
    fn way((arc, reversed): &Travelled) -> ([DVec2; 2], [DVec2; 2]) {
        let (a, b) = geom2::ends(arc).unwrap();
        let ends = if *reversed { [b, a] } else { [a, b] };
        let dir = |at_end| geom2::travel_dir(arc, *reversed, at_end).unwrap();
        (ends, [dir(false), dir(true)])
    }

    fn smooth(p: [DVec2; 2], t: [DVec2; 2]) {
        let Some(Biarc::Two(a, b)) = join(p, t) else {
            panic!("two arcs from {p:?} along {t:?}");
        };
        let ((ea, ta), (eb, tb)) = (way(&a), way(&b));
        for (got, want) in [
            (ea[0], p[0]),
            (ea[1], eb[0]),
            (eb[1], p[1]),
            (ta[0], t[0]),
            (ta[1], tb[0]),
            (tb[1], t[1]),
        ] {
            assert!(got.distance(want) < 1e-9, "{got} {want}");
        }
    }

    #[test]
    fn the_arcs_are_tangent_at_three_places() {
        let v = DVec2::new;
        let at = |deg: f64| DVec2::from_angle(deg.to_radians());
        // Round a corner, an S, back beside itself, and out of the way.
        smooth([v(0.0, 0.0), v(40.0, 20.0)], [at(0.0), at(90.0)]);
        smooth([v(0.0, 0.0), v(40.0, 20.0)], [at(0.0), at(0.0)]);
        smooth([v(0.0, 0.0), v(5.0, 30.0)], [at(10.0), at(175.0)]);
        smooth([v(3.0, -2.0), v(-20.0, 8.0)], [at(30.0), at(70.0)]);
    }

    #[test]
    fn one_arc_where_one_is_enough() {
        // A quarter circle about (0, 10).
        let ends = [DVec2::ZERO, DVec2::new(10.0, 10.0)];
        let Some(Biarc::One((arc, _))) = join(ends, [DVec2::X, DVec2::Y]) else {
            panic!("one arc");
        };
        assert!(matches!(arc, SketchEntity::Arc { center, .. }
            if center.distance(DVec2::new(0.0, 10.0)) < 1e-9));
    }

    #[test]
    fn a_straight_way_is_no_arc() {
        let ends = [DVec2::ZERO, DVec2::new(10.0, 0.0)];
        assert!(join(ends, [DVec2::X, DVec2::X]).is_none());
        // Nearly straight: the radius is out of sight.
        let ends = [DVec2::ZERO, DVec2::new(10.0, 1e-5)];
        assert!(join(ends, [DVec2::X, DVec2::X]).is_none());
        // Backwards along the same line: no length is left for the arcs.
        let ends = [DVec2::ZERO, DVec2::new(-10.0, 0.0)];
        assert!(join(ends, [DVec2::X, DVec2::X]).is_none());
    }
}
