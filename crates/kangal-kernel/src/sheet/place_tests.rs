// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a wall starts, leans and stops, and joggles, against values worked
//! out by hand.

use super::tests::{base, bounds, valid};
use super::*;

const T: f64 = 2.0;
const R: f64 = 4.0;

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

fn plate() -> SheetPart {
    let params = SheetParams::new(T, R);
    base(100.0, 60.0, &params, MaterialSide::Positive).part
}

fn spec(turn: f64) -> WallOnEdgeSpec {
    let edge = EdgeRef { wall: 0, edge: 1 };
    WallOnEdgeSpec::new(edge, 30.0, turn.to_radians(), BendSide::Positive)
        .with_height_type(HeightType::Straight)
}

/// How far the support is cut back from its edge.
fn back(spec: &WallOnEdgeSpec) -> f64 {
    let made = wall_on_edge(&plate(), spec).unwrap();
    valid(&made.solid);
    100.0 - made.bend.edge_points[0].x
}

#[test]
fn the_place_of_the_bend_in_words() {
    // The setback S, and what the inner face at the edge gives back.
    for (turn, setback, inner) in [
        (60.0, 3.464102, 2.309401),
        (90.0, 6.0, 2.0),
        (120.0, 10.392305, 2.309401),
    ] {
        near(back(&spec(turn)), setback);
        near(back(&spec(turn).inverted(true)), setback - inner);
        near(back(&spec(turn).with_start(BendStart::Bend)), 0.0);
        let outermost = spec(turn).with_start(BendStart::Outermost);
        near(back(&outermost), setback.min(R + T));
    }
    // Nothing of the sheet lies past the edge.
    let leaning = spec(120.0).with_start(BendStart::Outermost);
    let made = wall_on_edge(&plate(), &leaning).unwrap();
    assert!(bounds(&made.solid).1.x <= 100.0 + 1e-6);
}

#[test]
fn a_wall_stops_at_a_slanted_plane() {
    let normal = DVec3::new(0.0, 0.1, 1.0);
    let until = Until {
        point: DVec3::new(0.0, 0.0, 40.0),
        normal,
        offset: 1.5,
    };
    for turned in [
        until,
        Until {
            normal: -normal,
            ..until
        },
    ] {
        let made = wall_on_edge(&plate(), &spec(80.0).up_to(Some(turned))).unwrap();
        valid(&made.solid);
        let n = normal.normalize();
        let before = |p: &DVec3| (until.point - *p).dot(n);
        let nearest = made.solid.vertices.iter().map(before);
        near(nearest.fold(f64::MAX, f64::min), 1.5);
        // The top edge follows the plane: both its inner corners are as near.
        let wall = &made.part.walls[1];
        let top = [1, 2].map(|i| {
            [0.0, T]
                .map(|h| before(&wall.plane.point(wall.region.outer.points[i], h)))
                .into_iter()
                .fold(f64::MAX, f64::min)
        });
        near(top[0], 1.5);
        near(top[1], 1.5);
    }
    // A plane the wall runs along is never met.
    let along = Until {
        point: DVec3::new(200.0, 0.0, 0.0),
        normal: DVec3::X,
        offset: 0.0,
    };
    assert!(wall_on_edge(&plate(), &spec(90.0).up_to(Some(along))).is_err());
}

#[test]
fn the_ends_of_a_wall_lean() {
    let lean = 30.0_f64.to_radians();
    let made = wall_on_edge(&plate(), &spec(90.0).with_ends([-lean, 0.0])).unwrap();
    let plain = wall_on_edge(&plate(), &spec(90.0)).unwrap();
    // A triangle less, 30 high.
    let less = 30.0 * 30.0 * lean.tan() / 2.0 * T;
    near(valid(&plain.solid) - valid(&made.solid), less);
    valid(&made.part.flat_pattern().unwrap().solid);
    // Ends that meet below the top are refused.
    let steep = 60.0_f64.to_radians();
    assert!(wall_on_edge(&plate(), &spec(90.0).with_ends([-steep, -steep])).is_err());
}

#[test]
fn a_wall_takes_its_angle_from_a_face() {
    let part = plate();
    let edge = EdgeRef { wall: 0, edge: 1 };
    let turn = |normal: DVec3, square: bool| {
        turn_to(&part, edge, BendSide::Positive, normal, square).map(f64::to_degrees)
    };
    // A face that leans by 70 degrees from the base about y.
    let a = 70.0_f64.to_radians();
    let normal = DVec3::new(a.sin(), 0.0, -a.cos());
    near(turn(normal, false).unwrap(), 70.0);
    near(turn(-normal, false).unwrap(), 70.0);
    near(turn(normal, true).unwrap(), 160.0);
    // In line with the base, and a face the edge does not run along.
    assert!(turn(DVec3::Z, false).is_err());
    near(turn(DVec3::Z, true).unwrap(), 90.0);
    assert!(turn(DVec3::new(0.3, 1.0, 0.0), false).is_err());
}

#[test]
fn a_joggle_lifts_the_sheet_by_its_height() {
    // R1 = R2 = 1, T = 1, height 2. The bends lift by 3 (1 - cos 45) = 0.878680
    // and the straight piece by its sine; along the sheet they reach 3 sin 45.
    let sum = 3.0;
    let turn = 45.0_f64.to_radians();
    let straight = joggle_straight(2.0, turn, sum);
    near(straight, 1.5857864);
    near(joggle_run(turn, straight, sum), 3.2426407);
    near(steepest_joggle(2.0, sum).to_degrees(), 70.528779);
    let params = SheetParams::new(1.0, 1.0);
    let flat = base(60.0, 20.0, &params, MaterialSide::Positive);
    let spec = BendLineSpec {
        wall: 0,
        line: [DVec2::new(40.0, 0.0), DVec2::new(40.0, 20.0)],
        angle: turn,
        side: BendSide::Positive,
        radius: None,
        k_factor: None,
        flip_fixed: false,
        place: BendLinePlace::Fixed,
    };
    let made = joggle_from_flat(&flat.part, &spec, 2.0).unwrap();
    valid(&made.solid);
    let [low, high] = [0, 2].map(|w| made.part.walls[w].plane);
    near(low.normal().dot(high.normal()), 1.0);
    near((high.origin - low.origin).dot(low.normal()), 2.0);
    near(high.origin.x - 40.0, 3.2426407);
    let pattern = made.part.flat_pattern().unwrap();
    near(pattern.extent().x, 60.0);
    near(valid(&pattern.solid), 60.0 * 20.0);
    // Too steep for the height.
    let steep = BendLineSpec {
        angle: 80.0_f64.to_radians(),
        ..spec
    };
    assert!(joggle_from_flat(&flat.part, &steep, 2.0).is_err());
}

#[test]
fn a_line_at_the_outer_corner_holds_the_size_of_the_side_that_stays() {
    let params = SheetParams::new(T, R);
    let flat = base(100.0, 60.0, &params, MaterialSide::Positive);
    let spec = BendLineSpec {
        wall: 0,
        line: [DVec2::new(70.0, 0.0), DVec2::new(70.0, 60.0)],
        angle: PI / 2.0,
        side: BendSide::Positive,
        radius: None,
        k_factor: None,
        flip_fixed: false,
        place: BendLinePlace::Mould,
    };
    let made = bend_from_flat(&flat.part, &spec).unwrap();
    valid(&made.solid);
    near(bounds(&made.solid).1.x, 70.0);
}

#[test]
fn a_rolled_border_stays_clear_of_its_sheet() {
    let limit = 2.0 * PI - (R / (R + T)).acos();
    assert!(roll_clears(R, T, 1.5 * PI, R));
    assert!(!roll_clears(R, T, 1.5 * PI, R + 0.01));
    assert!(roll_clears(R, T, limit - 1e-6, 0.0));
    assert!(!roll_clears(R, T, limit + 1e-3, 0.0));
}
