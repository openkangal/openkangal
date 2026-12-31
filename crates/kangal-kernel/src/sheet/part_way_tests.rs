// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stamps pressed part way against volumes worked out by hand. The sheet is
//! 200 x 100 x 2.

use super::*;
use crate::measure::solid_properties;
use std::f64::consts::PI;

const T: f64 = 2.0;
const WHOLE: f64 = 40_000.0;

fn plate() -> SheetPart {
    let p = [(0.0, 0.0), (200.0, 0.0), (200.0, 100.0), (0.0, 100.0)];
    let region = Region {
        outer: Loop::polygon(p.map(DVec2::from).to_vec(), vec![0, 1, 2, 3]),
        holes: Vec::new(),
    };
    let params = SheetParams::new(T, 3.0);
    super::plate(&Plane::XY, region, &params, MaterialSide::Positive)
        .unwrap()
        .part
}

fn pin(depth: f64) -> StampShape {
    StampShape::PartWay {
        points: vec![DVec2::ZERO],
        segs: Vec::new(),
        width: 10.0,
        depth,
    }
}

fn pressed(shape: &StampShape, back: bool) -> Result<(SheetPart, Solid), SheetError> {
    let at = StampPlace {
        at: DVec2::new(100.0, 50.0),
        turn: 0.0,
    };
    stamp(&plate(), &Plane::XY, shape, &[at], back, 0)
}

/// What of the solid lies above and below the sheet and what is missing in it.
fn moved(solid: &Solid) -> [f64; 3] {
    let volume = |s: &Solid| solid_properties(s).unwrap().volume;
    let p = [(-1.0, -1.0), (201.0, -1.0), (201.0, 101.0), (-1.0, 101.0)];
    let area = [Region {
        outer: Loop::polygon(p.map(DVec2::from).to_vec(), vec![0, 1, 2, 3]),
        holes: Vec::new(),
    }];
    let within = |from: f64, to: f64| {
        let slab = crate::prism::prism(&Plane::XY, &area, from, to).0;
        match crate::boolean::intersect(solid, &slab).unwrap() {
            crate::boolean::BooleanResult::Solid { solid, .. } => volume(&solid),
            crate::boolean::BooleanResult::Empty => 0.0,
        }
    };
    [within(T, 9.0), within(-9.0, 0.0), WHOLE - within(0.0, T)]
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.0), "{a} is not {b}");
}

/// Round of 10, 1 deep: 78.540 mm3 on each side.
#[test]
fn as_much_stands_out_as_is_sunk() {
    let one = 25.0 * PI;
    for (back, sides) in [(false, [one, 0.0, one]), (true, [0.0, one, one])] {
        let (part, solid) = pressed(&pin(1.0), back).unwrap();
        assert_eq!(solid.lumps.len(), 1);
        close(solid_properties(&solid).unwrap().volume, WHOLE);
        for (is, right) in moved(&solid).into_iter().zip(sides) {
            close(is, right);
        }
        // Nothing is cut for it in the flat sheet.
        let own = &part.walls[0].stamps[0];
        assert!(own.slits().is_empty() && own.flat_hole().is_none());
        close(own.outline().exact_area().abs(), one);
        // An end, a floor and both sides, each with a number.
        let mut faces: Vec<_> = part.stamp_faces(&solid).iter().map(|f| f.3).collect();
        faces.sort_unstable();
        assert_eq!(faces[..2], [0, 1]);
        assert!(
            faces[2..].iter().any(|k| k % 2 == 0) && faces.iter().any(|k| *k > 2 && k % 2 == 1)
        );
        assert_eq!(solid.faces.len(), 6 + faces.len());
    }
}

/// 30 long between the middles of its ends, 6 wide, 0.5 deep.
#[test]
fn a_line_is_pressed_with_round_ends() {
    let shape = StampShape::PartWay {
        points: vec![DVec2::new(-15.0, 0.0), DVec2::new(15.0, 0.0)],
        segs: vec![Seg::Line],
        width: 6.0,
        depth: 0.5,
    };
    let (_, solid) = pressed(&shape, false).unwrap();
    let own = 0.5 * (180.0 + 9.0 * PI);
    for (is, right) in moved(&solid).into_iter().zip([own, 0.0, own]) {
        close(is, right);
    }
}

/// Beside a bend the faces of the wall and of the bend stay apart.
#[test]
fn a_pin_beside_a_bend_leaves_the_other_faces_alone() {
    let edge = EdgeRef { wall: 0, edge: 1 };
    let spec = WallOnEdgeSpec::new(edge, 30.0, 0.5 * PI, BendSide::Positive);
    let bent = wall_on_edge(&plate(), &spec).unwrap();
    let at = StampPlace {
        at: DVec2::new(180.0, 50.0),
        turn: 0.0,
    };
    let (part, solid) = stamp(&bent.part, &Plane::XY, &pin(1.0), &[at], false, 0).unwrap();
    let own = part.stamp_faces(&solid).len();
    assert_eq!(solid.faces.len(), bent.solid.faces.len() + own);
    let volume = |s: &Solid| solid_properties(s).unwrap().volume;
    close(volume(&solid), volume(&bent.solid));
}

#[test]
fn pressed_as_far_as_the_sheet_is_thick_it_is_refused() {
    for depth in [T, 3.0] {
        assert!(matches!(
            pressed(&pin(depth), false),
            Err(SheetError::Refused(_))
        ));
    }
    assert!(matches!(
        pressed(&pin(0.0), false),
        Err(SheetError::BadValue(_))
    ));
}
