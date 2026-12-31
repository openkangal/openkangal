// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls with closed corners against volumes worked out by hand.

use crate::body::extract_faces;
use crate::boolean::split::{plane_cutter, split, Keep};
use crate::brep::{FaceId, Solid};
use crate::check::check_solid;
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::{make_box, make_cylinder, make_sphere};
use crate::surface_solid::{thicken_faces, ThickenError};
use crate::wall_corners::WallCorners::{self, Mitred, Open, Round};
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// The faces of `solid` whose normal in the middle `take` accepts, as a sheet.
fn skin(solid: &Solid, take: impl Fn(DVec3) -> bool) -> Solid {
    let faces: Vec<FaceId> = (0..solid.faces.len())
        .filter(|&f| take(solid.faces[f].normal(DVec2::ZERO)))
        .collect();
    extract_faces(solid, &faces).unwrap().sheet
}

fn wall(sheet: &Solid, front: f64, back: f64, corners: WallCorners) -> f64 {
    let t = thicken_faces(sheet, front, back, &[], corners).unwrap();
    check_solid(&t.solid).unwrap();
    assert_eq!(t.solid.faces.len(), t.faces.len());
    solid_properties(&t.solid).unwrap().volume
}

fn near(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-6 * want, "{got} vs {want}");
}

/// Two plates at a right angle, 100 long, 50 and 30 wide, 2 thick outwards.
#[test]
fn two_plates_at_a_right_angle() {
    let block = make_box(&Frame::WORLD, 50.0, 30.0, 100.0).unwrap();
    let sheet = skin(&block, |n| n.y < -0.5 || n.x > 0.5);
    let slabs = 2.0 * 100.0 * (50.0 + 30.0);
    near(wall(&sheet, 2.0, 0.0, Mitred), slabs + 400.0);
    near(wall(&sheet, 2.0, 0.0, Round), slabs + 100.0 * PI);
    // Inwards there is no notch; the two share 2 x 2.
    near(wall(&sheet, 0.0, 2.0, Mitred), slabs - 400.0);
    near(wall(&sheet, 0.0, 2.0, Open), slabs - 400.0);
}

/// Thicknesses of 2 and 3 meet in a corner of 2 x 3, also when a round is asked.
#[test]
fn two_thicknesses_meet_in_a_mitre() {
    let block = make_box(&Frame::WORLD, 50.0, 30.0, 100.0).unwrap();
    let sheet = skin(&block, |n| n.y < -0.5 || n.x > 0.5);
    let across = (0..2)
        .find(|&f| sheet.faces[f].normal(DVec2::ZERO).x > 0.5)
        .unwrap();
    for corners in [Mitred, Round] {
        let t = thicken_faces(&sheet, 2.0, 0.0, &[(across, [3.0, 0.0])], corners).unwrap();
        check_solid(&t.solid).unwrap();
        let want = 100.0 * (50.0 * 2.0 + 30.0 * 3.0 + 6.0);
        near(solid_properties(&t.solid).unwrap().volume, want);
    }
}

/// Every edge and corner of a box 60 x 40 x 20, grown by 10.
#[test]
fn a_box_grown_by_ten() {
    let block = make_box(&Frame::WORLD, 60.0, 40.0, 20.0).unwrap();
    let sheet = skin(&block, |_| true);
    near(
        wall(&sheet, 10.0, 0.0, Mitred),
        80.0 * 60.0 * 40.0 - 48000.0,
    );
    let edges = PI * 100.0 * 120.0;
    let round = 88000.0 + edges + 4.0 / 3.0 * PI * 1000.0;
    near(wall(&sheet, 10.0, 0.0, Round), round);
}

/// Three faces of a box: one vertex and three edges that end on the border.
#[test]
fn three_faces_at_one_vertex() {
    let block = make_box(&Frame::WORLD, 60.0, 40.0, 20.0).unwrap();
    let sheet = skin(&block, |n| n.x + n.y + n.z > 0.5);
    let want = 62.0 * 42.0 * 22.0 - 48000.0;
    near(wall(&sheet, 2.0, 0.0, Mitred), want);
    let slabs = 2.0 * (2400.0 + 1200.0 + 800.0);
    near(
        wall(&sheet, 2.0, 0.0, Round),
        slabs + PI * 120.0 + PI * 8.0 / 6.0,
    );
}

/// A can of radius 10 and height 20: the rims turn about its axis.
#[test]
fn the_rims_of_a_can() {
    let can = make_cylinder(&Frame::WORLD, 10.0, 20.0).unwrap();
    let sheet = skin(&can, |_| true);
    near(wall(&sheet, 2.0, 0.0, Mitred), PI * (144.0 * 24.0 - 2000.0));
    // Area, half the mean bend and a ball: the volume of a grown convex body.
    let area = 600.0 * PI;
    let bend = PI * 20.0 + PI * PI * 10.0;
    let round = area * 2.0 + bend * 4.0 + 4.0 / 3.0 * PI * 8.0;
    near(wall(&sheet, 2.0, 0.0, Round), round);
}

/// A wall that begins off the surface: its corners are mitred as a whole, but
/// not rounded. Inwards from 1 to 3: 48 x 2 and 27 x 2 across, 100 long.
#[test]
fn a_wall_off_the_surface() {
    let block = make_box(&Frame::WORLD, 50.0, 30.0, 100.0).unwrap();
    let sheet = skin(&block, |n| n.y < -0.5 || n.x > 0.5);
    let across = 49.0 * 29.0 - 47.0 * 27.0;
    near(wall(&sheet, -1.0, 3.0, Mitred), 100.0 * across);
    let made = thicken_faces(&sheet, -1.0, 3.0, &[], Round);
    assert!(matches!(made, Err(ThickenError::Corner { .. })), "{made:?}");
}

/// A round bar cut off at a slant: the angle at the rim changes all along it,
/// which no slab and no piece at the corner follows. The bar grown by 2 is
/// one of radius 12 up to the plane moved by 2.
#[test]
fn a_bar_cut_at_a_slant() {
    let bar = make_cylinder(&Frame::WORLD, 10.0, 60.0).unwrap();
    let normal = DVec3::new(-0.5, 0.0, 1.0);
    let plane = plane_cutter(DVec3::Z * 20.0, normal, &bar).unwrap();
    let cut = split(&bar, &plane, Keep::Back).unwrap().body;
    let sheet = skin(&cut, |n| n.z > -0.5);
    let more = 2.0 * 1.25_f64.sqrt();
    let grown = PI * (144.0 * (20.0 + more) - 100.0 * 20.0);
    near(wall(&sheet, 2.0, 0.0, Mitred), grown);
    let lost = PI * (100.0 * 20.0 - 64.0 * (20.0 - more));
    near(wall(&sheet, 0.0, 2.0, Mitred), lost);
    let round = thicken_faces(&sheet, 2.0, 0.0, &[], Round);
    assert!(matches!(round, Err(ThickenError::Corner { .. })));
}

/// The cap of a ball of radius 50 inside a bore of radius 20: the sides of its
/// wall stand along the normals.
#[test]
fn the_cap_of_a_ball() {
    let ball = make_sphere(&Frame::WORLD, 50.0).unwrap().into_sheet();
    let plane = plane_cutter(DVec3::Z * 2100.0_f64.sqrt(), DVec3::Z, &ball).unwrap();
    let cap = split(&ball, &plane, Keep::Front).unwrap().body;
    for (front, back, want) in [(2.0, 0.0, 2729.0632), (0.0, 2.0, 2519.2429)] {
        let got = wall(&cap, front, back, Mitred);
        assert!((got - want).abs() < 1e-5 * want, "{got}");
    }
}
