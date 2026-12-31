// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bends and openings across them against answers worked out apart from this
//! code. An area S of a bend's strip takes the volume S T (R + T/2) / (R + K T),
//! one of a wall S T: they are equal at K = 0.5 only, so K is typed.

use super::tests::{base, bend, valid};
use super::*;
use crate::profile::circle_points;
use std::f64::consts::FRAC_PI_2;

const T: f64 = 1.8;
const R: f64 = 4.5;

fn near(a: f64, b: f64, share: f64) {
    assert!((a - b).abs() <= share * b.abs(), "{a} is not {b}");
}

/// Legs 46 and 33 to the outer faces, 60 wide, bent square.
fn bracket(k: KFactor) -> WallOnEdge {
    let p = SheetParams {
        k_factor: k,
        ..SheetParams::new(T, R)
    };
    let plate = base(46.0, 60.0, &p, MaterialSide::Positive);
    let edge = EdgeRef { wall: 0, edge: 1 };
    bend(&plate.part, edge, 33.0, FRAC_PI_2, BendSide::Positive)
}

/// Where the bend begins on the lying leg.
const TANGENT: f64 = 46.0 - R - T;

fn slot(width: f64, allowance: f64) -> Region {
    let (x0, x1) = (TANGENT - 6.0, TANGENT + allowance + 8.0);
    let (y0, y1) = (30.0 - 0.5 * width, 30.0 + 0.5 * width);
    let points = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let points = points.map(|p| DVec2::new(p.0, p.1)).to_vec();
    Region {
        outer: Loop::polygon(points, vec![0, 1, 2, 3]),
        holes: Vec::new(),
    }
}

#[test]
fn a_circle_over_a_bend_takes_what_the_neutral_layer_says() {
    for (k, allowance, flat, strip, gone) in [
        (
            KFactor::Value(0.33),
            8.001636,
            74.401636,
            172.073929,
            702.844754,
        ),
        (
            KFactor::Value(0.5),
            8.482300,
            74.882300,
            181.878143,
            684.238880,
        ),
        (KFactor::Din, 8.269515, 74.669515, 177.549435, 692.462328),
    ] {
        let made = bracket(k);
        near(made.bend.allowance(), allowance, 1e-6);
        let whole = made.part.flat_pattern().unwrap();
        near(whole.extent().x, flat, 1e-6);
        let center = DVec2::new(TANGENT + 0.5 * allowance, 30.0);
        let round = Region {
            outer: Loop {
                points: circle_points(center, 11.0),
                kind: LoopKind::Circle {
                    center,
                    radius: 11.0,
                },
                src: vec![0],
                segs: Vec::new(),
            },
            holes: Vec::new(),
        };
        let cut = cutout_over_bends(&made.part, &Plane::XY, &[round], 0).unwrap();
        near(valid(&made.solid) - valid(&cut.1), gone, 1e-4);
        let left = cut.0.bend_regions(0).unwrap();
        let left: f64 = left.iter().map(|r| r.outer.exact_area()).sum();
        near(60.0 * allowance - left, strip, 1e-5);
        // The flat loses the whole circle whatever K is.
        let open = cut.0.flat_pattern().unwrap();
        let holes: f64 = open.region.holes.iter().map(|h| h.exact_area().abs()).sum();
        near(holes, 380.132711, 1e-6);
        if k == KFactor::Din {
            // Its two far points, on the inner faces.
            let far = [-11.0, 11.0].map(|x| {
                let q = DVec3::new(center.x + x, 30.0, T);
                whole.to_folded(q).expect("on the sheet")
            });
            near(far[0].distance(far[1]), 16.072880, 1e-6);
        }
    }
}

#[test]
fn a_slot_over_a_bend_and_one_as_wide_as_the_sheet() {
    let made = bracket(KFactor::Din);
    let allowance = made.bend.allowance();
    let cut = slot(9.0, allowance);
    near(cut.outer.exact_area(), 200.425631, 1e-6);
    let (part, solid, _) = cutout_over_bends(&made.part, &Plane::XY, &[cut], 0).unwrap();
    near(valid(&made.solid) - valid(&solid), 364.213263, 1e-4);
    let open = part.flat_pattern().unwrap();
    near(open.region.holes[0].exact_area().abs(), 200.425631, 1e-6);
    // From side to side it parts the sheet.
    let through = slot(60.0, allowance);
    match cutout_over_bends(&made.part, &Plane::XY, &[through], 0) {
        Err(SheetError::Refused(why)) => assert!(why.contains("pieces"), "{why}"),
        other => panic!("{:?}", other.map(|m| m.1.lumps.len())),
    }
}

#[test]
fn a_point_past_the_tangent_line_lies_on_a_radius_of_the_bend() {
    let flat = bracket(KFactor::Din).part.flat_pattern().unwrap();
    // On the top of the sheet, the inner side, and on the bottom.
    for (z, along, up) in [(T, 2.427779, 2.511083), (0.0, 3.398890, 0.995516)] {
        let q = DVec3::new(TANGENT + 3.0, 20.0, z);
        let p = flat.to_folded(q).expect("in the bend");
        assert!((p.x - TANGENT - along).abs() < 1e-5, "{p}");
        assert!((p.z - up).abs() < 1e-5 && (p.y - 20.0).abs() < 1e-9, "{p}");
        assert!(flat.to_flat(p).expect("and back").distance(q) < 1e-6);
    }
}

#[test]
fn an_inside_angle_of_45_turns_the_sheet_by_135() {
    let p = SheetParams::new(2.0, 2.0);
    let plate = base(46.0, 60.0, &p, MaterialSide::Positive);
    let edge = EdgeRef { wall: 0, edge: 1 };
    let turn = 135_f64.to_radians();
    let made = bend(&plate.part, edge, 33.0, turn, BendSide::Positive);
    near(made.bend.allowance(), 6.245129, 1e-6);
}
