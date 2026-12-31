// SPDX-License-Identifier: AGPL-3.0-or-later
//! Closed corners, against angles and distances worked out by hand.

use super::tests::{base, valid};
use super::*;

const T: f64 = 2.0;
const R: f64 = 4.0;
const GAP: f64 = 0.5;

/// A plate with walls on two neighbouring edges, turned by `turns` degrees.
fn tray(turns: [f64; 2]) -> SheetPart {
    let params = SheetParams::new(T, R).with_corner(CornerRelief::None);
    let mut part = base(100.0, 80.0, &params, MaterialSide::Positive).part;
    for (edge, turn) in [1, 2].into_iter().zip(turns) {
        let spec = WallOnEdgeSpec::new(
            EdgeRef { wall: 0, edge },
            30.0,
            turn.to_radians(),
            BendSide::Positive,
        );
        part = wall_on_edge(&part, &spec).unwrap().part;
    }
    part
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

/// How the end `edge` of a wall leans from square to its bend, in degrees.
fn lean(part: &SheetPart, e: EdgeRef) -> f64 {
    let p = &part.walls[e.wall].region.outer.points;
    let d = p[(e.edge + 1) % p.len()] - p[e.edge];
    (d.y / d.x).abs().atan().to_degrees()
}

/// The corners of the end face of a wall, inner and outer.
fn end_points(part: &SheetPart, e: EdgeRef) -> Vec<DVec3> {
    let wall = &part.walls[e.wall];
    let p = &wall.region.outer.points;
    [p[e.edge], p[(e.edge + 1) % p.len()]]
        .iter()
        .flat_map(|q| [0.0, T].map(|h| wall.plane.point(*q, part.offset + h)))
        .collect()
}

#[test]
fn walls_that_lean_meet_a_gap_apart_all_along() {
    for (turns, leans) in [
        ([80.0, 80.0], [9.851076, 9.851076]),
        ([80.0, 60.0], [29.621652, 8.682204]),
        ([90.0, 90.0], [0.0, 0.0]),
    ] {
        let part = tray(turns);
        let corners = open_corners(&part);
        assert_eq!(corners.len(), 1, "{turns:?}");
        let pair = corners[0];
        assert_eq!(corner_partner(&part, pair[0]), Some(pair[1]));
        assert_eq!(corner_partner(&part, pair[1]), Some(pair[0]));
        let closed = close_corner(&part, pair, Closing::EdgeToEdge, GAP).unwrap();
        for (e, own) in pair.into_iter().zip(leans) {
            near(lean(&closed, e), own);
        }
        // The inner edges of both ends run side by side at the gap.
        let inner = pair.map(|e| {
            let wall = &closed.walls[e.wall];
            let p = &wall.region.outer.points;
            [p[e.edge], p[(e.edge + 1) % p.len()]].map(|q| wall.plane.point(q, T))
        });
        let along = (inner[0][1] - inner[0][0]).normalize();
        let apart = inner[1][0] - inner[0][0];
        near((apart - along * apart.dot(along)).length(), GAP);
        valid(&closed.solid().unwrap());
        valid(&closed.flat_pattern().unwrap().solid);
    }
}

#[test]
fn one_wall_goes_over_the_other() {
    let part = tray([80.0, 80.0]);
    let pair = open_corners(&part)[0];
    let over = close_corner(&part, pair, Closing::Over(1.0), GAP).unwrap();
    let first = &over.walls[pair[0].wall].plane;
    // The second wall ends a gap away from the inner face of the first.
    let least = end_points(&over, pair[1])
        .iter()
        .map(|p| (first.origin - *p).dot(first.normal()).abs() - T)
        .fold(f64::MAX, f64::min);
    near(least, GAP);
    // The first covers all of it: its end lies no nearer than the outer face.
    let second = &over.walls[pair[1].wall].plane;
    let most = end_points(&over, pair[0])
        .iter()
        .map(|p| (*p - second.origin).dot(second.normal()))
        .fold(f64::MIN, f64::max);
    assert!(most <= over.offset + 1e-6, "{most}");
    valid(&over.solid().unwrap());
    // Walls that would touch are refused.
    assert!(close_corner(&part, pair, Closing::EdgeToEdge, 0.0).is_err());
    assert!(close_corner(&part, pair, Closing::Over(1.5), GAP).is_err());
}

#[test]
fn walls_that_do_not_stand_side_by_side_have_no_corner() {
    let params = SheetParams::new(T, R);
    let plate = base(100.0, 80.0, &params, MaterialSide::Positive).part;
    let mut part = plate;
    for edge in [1, 3] {
        let e = EdgeRef { wall: 0, edge };
        let spec = WallOnEdgeSpec::new(e, 30.0, PI / 2.0, BendSide::Positive);
        part = wall_on_edge(&part, &spec).unwrap().part;
    }
    assert!(open_corners(&part).is_empty());
}
