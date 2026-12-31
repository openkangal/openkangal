// SPDX-License-Identifier: AGPL-3.0-or-later
//! A corner of two lines rounded by two arcs with radii of their own, tangent
//! to the lines and to each other (docs/design/sketch-options.md, "A corner of
//! two arcs"): a flat arc that runs into a tight one, for handles and shells.

use super::Plan;
use crate::geom2;
use crate::sketch::SketchEntity;
use glam::DVec2;

/// Both arcs and where they leave the lines.
pub(super) struct TwoArcs {
    /// From the corner to the first arc, along the first side.
    pub first: f64,
    /// From the corner to the second arc, along the second side.
    pub second: f64,
    pub arcs: [SketchEntity; 2],
}

/// The arcs of radius `r1` and `r2` in a corner whose sides run along the unit
/// vectors `e1` and `e2`, away from it. The first turns by `share` of the
/// whole. `None` where the lines make no corner, or an arc has no room.
pub(super) fn two_arcs(
    corner: DVec2,
    [e1, e2]: [DVec2; 2],
    [r1, r2]: [f64; 2],
    share: f64,
) -> Option<TwoArcs> {
    // Travelled in along the first side and out along the second.
    let (way, out) = (-e1, e2);
    let turn = way.perp_dot(out).atan2(way.dot(out));
    let (left, u) = (turn.signum(), turn.abs());
    if u < 1e-9 || std::f64::consts::PI - u < 1e-9 || r1 <= geom2::EPS || r2 <= geom2::EPS {
        return None;
    }
    let u1 = share * u;
    let x = r1 * u1.sin() + r2 * (u.sin() - u1.sin());
    let y = r1 * (1.0 - u1.cos()) + r2 * (u1.cos() - u.cos());
    let second = y / u.sin();
    let first = x - second * u.cos();
    if first <= geom2::EPS || second <= geom2::EPS {
        return None;
    }
    let normal = way.perp() * left;
    let start = corner + e1 * first;
    let end = corner + e2 * second;
    let c1 = start + normal * r1;
    let meet = start + way * (r1 * u1.sin()) + normal * (r1 * (1.0 - u1.cos()));
    let c2 = end + out.perp() * (left * r2);
    let arc = |center, a, b| {
        let (start, end) = if left > 0.0 { (a, b) } else { (b, a) };
        SketchEntity::Arc { center, start, end }
    };
    Some(TwoArcs {
        first,
        second,
        arcs: [arc(c1, start, meet), arc(c2, meet, end)],
    })
}

/// `plan`, a corner of one arc between two lines, with a second arc of radius
/// `r2` beside the first; `None` where the lines are too short for it.
pub(super) fn beside(plan: &Plan, [c1, c2]: [&SketchEntity; 2], r2: f64) -> Option<Plan> {
    let corner = geom2::carrier_intersections(c1, c2).first().copied()?;
    let e = [plan.t1 - corner, plan.t2 - corner].map(|d| d.normalize_or_zero());
    let r1 = plan.size.0;
    let found = two_arcs(corner, e, [r1, r2], 0.5)?;
    let (t1, t2) = (corner + e[0] * found.first, corner + e[1] * found.second);
    let [first, second] = found.arcs;
    let t1_first = matches!(first, SketchEntity::Arc { start, .. } if start == t1);
    Some(Plan {
        t1,
        t2,
        keep1: geom2::survivor(c1, corner, t1)?,
        keep2: geom2::survivor(c2, corner, t2)?,
        joint: first,
        second: Some(second),
        t1_first,
        size: (r1, r2),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The corner at the origin, reached along +x, left turned by `u`.
    fn sides(u: f64) -> [DVec2; 2] {
        [-DVec2::X, DVec2::from_angle(u.to_radians())]
    }

    fn lengths(u: f64, r: [f64; 2], u1: f64) -> [f64; 2] {
        let t = two_arcs(DVec2::ZERO, sides(u), r, u1 / u).unwrap();
        [t.first, t.second]
    }

    #[test]
    fn the_sides_are_cut_where_they_are_by_hand() {
        for (u, r, u1, want) in [
            (90.0, [20.0, 10.0], 45.0, [17.071_068, 12.928_932]),
            (60.0, [20.0, 10.0], 20.0, [8.845_519, 6.469_872]),
            (90.0, [10.0, 10.0], 45.0, [10.0, 10.0]),
        ] {
            let got = lengths(u, r, u1);
            for k in 0..2 {
                assert!((got[k] - want[k]).abs() < 1e-6, "{got:?} {want:?}");
            }
        }
    }

    #[test]
    fn the_arcs_touch_each_other_whichever_way_the_corner_turns() {
        for u in [90.0, -90.0, 130.0] {
            let t = two_arcs(DVec2::ZERO, sides(u), [20.0, 10.0], 0.5).unwrap();
            let round = |a: &SketchEntity| match *a {
                SketchEntity::Arc { center, start, end } => (center, start, end),
                _ => panic!("an arc"),
            };
            let ((c1, a1, b1), (c2, a2, b2)) = (round(&t.arcs[0]), round(&t.arcs[1]));
            // One inside the other: the centres lie r1 - r2 apart.
            assert!((c1.distance(c2) - 10.0).abs() < 1e-9);
            for (c, a, b, r) in [(c1, a1, b1, 20.0), (c2, a2, b2, 10.0)] {
                assert!((c.distance(a) - r).abs() < 1e-9);
                assert!((c.distance(b) - r).abs() < 1e-9);
            }
            // The meeting point is an end of both.
            assert!([a1, b1]
                .iter()
                .any(|p| [a2, b2].iter().any(|q| p.distance(*q) < 1e-9)));
        }
    }
}
