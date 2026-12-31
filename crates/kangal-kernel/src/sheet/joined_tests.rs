// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tabs and plates joined by a bend, against values worked out by hand.

use super::tests::{base, valid};
use super::*;

const T: f64 = 2.0;
const R: f64 = 4.0;

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

fn rectangle(x: [f64; 2], y: [f64; 2]) -> Region {
    let points = [(x[0], y[0]), (x[1], y[0]), (x[1], y[1]), (x[0], y[1])];
    Region {
        outer: Loop::polygon(
            points.iter().map(|p| DVec2::new(p.0, p.1)).collect(),
            vec![CORNER_SRC, CORNER_SRC + 1, CORNER_SRC + 2, CORNER_SRC + 3],
        ),
        holes: Vec::new(),
    }
}

fn plate() -> SheetPart {
    let params = SheetParams::new(T, R);
    base(100.0, 60.0, &params, MaterialSide::Positive).part
}

#[test]
fn a_tab_grows_the_wall_it_reaches_into() {
    let edge = EdgeRef { wall: 0, edge: 1 };
    let spec = WallOnEdgeSpec::new(edge, 30.0, PI / 2.0, BendSide::Positive);
    let part = wall_on_edge(&plate(), &spec).unwrap();
    let before = valid(&part.solid);
    // One over the edge, one that only touches it.
    for y in [[-15.0, 10.0], [-15.0, 0.0]] {
        let (grown, solid, w) = tab(&part.part, &Plane::XY, &rectangle([20.0, 40.0], y)).unwrap();
        assert_eq!(w, 0);
        near(valid(&solid) - before, 20.0 * 15.0 * T);
        let outer = &grown.walls[0].region.outer;
        // Three new edges, and the old ones keep their numbers.
        let new = outer.src.iter().filter(|s| corner_of(**s).is_some());
        assert_eq!(new.count(), 3);
        assert_eq!(outer.src.iter().filter(|s| **s == 0).count(), 2);
        valid(&grown.flat_pattern().unwrap().solid);
    }
    // On the upper face the same.
    let above = Plane {
        origin: DVec3::new(0.0, 0.0, T),
        ..Plane::XY
    };
    assert!(lies_in_a_wall(&part.part, &above));
    assert!(tab(&part.part, &above, &rectangle([20.0, 40.0], [-15.0, 10.0])).is_ok());
    // Beside the sheet, and over the bend.
    assert!(tab(
        &part.part,
        &Plane::XY,
        &rectangle([20.0, 40.0], [-15.0, -5.0])
    )
    .is_err());
    assert!(tab(
        &part.part,
        &Plane::XY,
        &rectangle([90.0, 120.0], [10.0, 20.0])
    )
    .is_err());
}

#[test]
fn a_plate_in_another_plane_is_joined_by_a_bend() {
    // 70 degrees inside the corner: it turns by 110.
    let a = 70.0_f64.to_radians();
    let up = DVec3::new(-a.cos(), 0.0, a.sin());
    let plane = Plane {
        origin: DVec3::new(100.0, 0.0, 0.0),
        x: DVec3::Y,
        y: up,
    };
    for side in [MaterialSide::Positive, MaterialSide::Negative] {
        let (made, host) = stand_plate(
            &plate(),
            &plane,
            &rectangle([10.0, 50.0], [1.0, 40.0]),
            side,
            R,
            KFactor::Din,
            BendRelief::None,
        )
        .unwrap();
        assert_eq!(host, 0);
        valid(&made.solid);
        near(made.bend.angle.to_degrees(), 110.0);
        near(made.bend.length(), 40.0);
        near(made.bend.allowance(), 9.217316);
        // The far edge stays where it was drawn.
        let wall = &made.part.walls[made.bend.child];
        let far = (wall.region.outer.points.iter())
            .map(|p| (wall.plane.point(*p, 0.0) - plane.origin).dot(up))
            .fold(f64::MIN, f64::max);
        near(far, 40.0);
        // Both walls end 5.712592 from the line of their inner faces.
        let base_end = made.bend.edge_points[0].x;
        let inner = match side {
            // The plate's thickness goes outwards: its inner face is drawn.
            MaterialSide::Positive => 100.0 - T / a.tan(),
            _ => 100.0 - T / a.sin() - T / a.tan(),
        };
        near(inner - base_end, 5.712592);
        valid(&made.part.flat_pattern().unwrap().solid);
    }
}

#[test]
fn a_plate_that_no_edge_runs_along_is_refused() {
    let plane = Plane {
        origin: DVec3::new(100.0, 0.0, 10.0),
        x: DVec3::new(0.6, 0.8, 0.0),
        y: DVec3::Z,
    };
    let area = rectangle([0.0, 40.0], [0.0, 30.0]);
    let made = stand_plate(
        &plate(),
        &plane,
        &area,
        MaterialSide::Positive,
        R,
        KFactor::Din,
        BendRelief::None,
    );
    assert!(made.is_err());
}
