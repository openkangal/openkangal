// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flanges, hems, tear drops, cutouts and bends from flat
//! (docs/design/sheetmetal-flanges.md).

use super::tests::{base, bend, bounds, samples, valid};
use super::*;
use crate::geom::Plane;
use std::f64::consts::{FRAC_PI_2, PI};

#[test]
fn a_flange_keeps_its_support_and_a_hem_folds_back_over_it() {
    let p = SheetParams::new(2.0, 3.0);
    let plate = base(60.0, 30.0, &p, MaterialSide::Positive);
    let spec = WallOnEdgeSpec::new(
        EdgeRef { wall: 0, edge: 1 },
        15.0,
        FRAC_PI_2,
        BendSide::Positive,
    )
    .with_height_type(HeightType::Straight)
    .keeping_support();
    let flange = wall_on_edge(&plate.part, &spec).unwrap();
    let (_, hi) = bounds(&flange.solid);
    assert!(
        (hi.x - 65.0).abs() < 1e-9 && (hi.z - 20.0).abs() < 1e-9,
        "{hi}"
    );
    valid(&flange.solid);
    // The flange's free end is its edge 1: a hem of radius 1 on it.
    let spec = WallOnEdgeSpec::new(EdgeRef { wall: 1, edge: 1 }, 6.0, PI, BendSide::Positive)
        .with_height_type(HeightType::Straight)
        .with_radius(1.0)
        .keeping_support();
    let hem = wall_on_edge(&flange.part, &spec).unwrap();
    valid(&hem.solid);
    let flat = hem.part.flat_pattern().unwrap();
    let ba = bend_allowance(FRAC_PI_2, 3.0, 2.0, KFactor::din(3.0, 2.0));
    let hb = bend_allowance(PI, 1.0, 2.0, KFactor::din(1.0, 2.0));
    assert!((flat.extent().x - (60.0 + ba + 15.0 + hb + 6.0)).abs() < 1e-9);
    for p in samples(&hem.part) {
        let q = flat.to_flat(p).expect("in the sheet");
        let back = flat.to_folded(q).expect("back");
        assert!(back.distance(p) < 1e-6, "{p} {q} {back}");
    }
}

#[test]
fn a_tear_drop_ends_just_above_the_sheet() {
    let p = SheetParams::new(1.0, 2.0);
    let plate = base(60.0, 30.0, &p, MaterialSide::Positive);
    let turn = tear_drop_turn(2.0, 10.0).unwrap();
    let spec = WallOnEdgeSpec::new(EdgeRef { wall: 0, edge: 1 }, 10.0, turn, BendSide::Positive)
        .with_height_type(HeightType::Straight)
        .keeping_support();
    let drop = wall_on_edge(&plate.part, &spec).unwrap();
    valid(&drop.solid);
    // The lowest point of the end stands the gap above the top face.
    let end = drop.part.walls[1].plane.point(DVec2::new(10.0, 0.0), 0.0);
    let near = drop
        .solid
        .vertices
        .iter()
        .map(|v| v.z)
        .filter(|&z| z > 1.0 + 1e-9)
        .fold(f64::MAX, f64::min);
    assert!(
        (near - (1.0 + tear_drop_gap(2.0))).abs() < 1e-6,
        "{near} {end}"
    );
    assert!(tear_drop_turn(2.0, 1.0).is_err());
}

#[test]
fn a_cutout_goes_through_the_wall_folded_and_flat() {
    let p = SheetParams::new(2.0, 3.0);
    let plate = base(60.0, 30.0, &p, MaterialSide::Positive);
    let wall = bend(
        &plate.part,
        EdgeRef { wall: 0, edge: 1 },
        20.0,
        FRAC_PI_2,
        BendSide::Positive,
    );
    let before = valid(&wall.solid);
    let circle = |x: f64, y: f64, r: f64| {
        regions(&find_loops(
            &[Curve2::Circle {
                center: DVec2::new(x, y),
                radius: r,
            }],
            1e-9,
        ))
    };
    // A hole in the base, then one in the upright wall through its plane.
    let (part, solid, w) = cutout(&wall.part, &Plane::XY, &circle(20.0, 15.0, 5.0), 0).unwrap();
    assert_eq!(w, 0);
    assert!((before - valid(&solid) - PI * 25.0 * 2.0).abs() < 1e-6);
    let upright = Plane {
        origin: part.walls[1].plane.origin,
        x: part.walls[1].plane.x,
        y: part.walls[1].plane.y,
    };
    let (part, solid, w) = cutout(&part, &upright, &circle(8.0, 15.0, 3.0), 1).unwrap();
    assert_eq!(w, 1);
    assert!((before - valid(&solid) - PI * 34.0 * 2.0).abs() < 1e-6);
    let flat = part.flat_pattern().unwrap();
    valid(&flat.solid);
    let plain = wall.part.flat_pattern().unwrap();
    assert!((valid(&plain.solid) - valid(&flat.solid) - PI * 34.0 * 2.0).abs() < 1e-6);
    // Across the bend: refused.
    assert!(matches!(
        cutout(&part, &Plane::XY, &circle(55.0, 15.0, 4.0), 2),
        Err(SheetError::Refused(_))
    ));
    // Nowhere on a wall: refused.
    assert!(cutout(&part, &Plane::XY, &circle(200.0, 15.0, 4.0), 2).is_err());
}

#[test]
fn bend_from_flat_keeps_the_outline_and_moves_what_is_bent_off() {
    let p = SheetParams::new(2.0, 3.0);
    let plate = base(100.0, 40.0, &p, MaterialSide::Positive);
    // A wall on the far edge first: the bend line carries it along.
    let wall = bend(
        &plate.part,
        EdgeRef { wall: 0, edge: 1 },
        20.0,
        FRAC_PI_2,
        BendSide::Positive,
    );
    let flat_before = wall.part.flat_pattern().unwrap();
    let spec = BendLineSpec {
        wall: 0,
        line: [DVec2::new(60.0, 0.0), DVec2::new(60.0, 40.0)],
        angle: FRAC_PI_2,
        side: BendSide::Positive,
        radius: None,
        k_factor: None,
        flip_fixed: false,
        place: BendLinePlace::Middle,
    };
    let bent = bend_from_flat(&wall.part, &spec).unwrap();
    valid(&bent.solid);
    let flat = bent.part.flat_pattern().unwrap();
    valid(&flat.solid);
    assert!((flat.extent() - flat_before.extent()).length() < 1e-9);
    for p in samples(&bent.part) {
        let q = flat.to_flat(p).expect("in the sheet");
        let back = flat.to_folded(q).expect("back");
        assert!(back.distance(p) < 1e-6, "{p} {q} {back}");
    }
    // Refused: a line that misses the wall, a corner inside the bend.
    for x in [150.0, 1.0] {
        let spec = BendLineSpec {
            line: [DVec2::new(x, 0.0), DVec2::new(x, 40.0)],
            ..spec
        };
        assert!(bend_from_flat(&plate.part, &spec).is_err(), "{x}");
    }
}
