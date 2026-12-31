// SPDX-License-Identifier: AGPL-3.0-or-later
//! Skins thickened after they were cut: by slanted planes, by a bore, by
//! another free-form surface (docs/design/gsd-offset-extrapolate-blend.md §1).
//! The wall along a cut follows a curve whose normal turns in a jump of its
//! rate at every knot line of the skin.

use super::fluency::{sheet, volume, wing_skin};
use crate::boolean::split::{plane_cutter, split, Keep};
use crate::brep::Solid;
use crate::surface_solid::thicken;
use crate::testing::cyl;
use crate::transform::Transform;
use glam::{DVec2, DVec3};

/// `sheet` thickened in front, behind and both ways. Whatever its curvature,
/// the two slabs side by side fill the third: their volumes add up.
fn thickened_all_ways(sheet: &Solid, front: f64, back: f64) -> f64 {
    let v = |a, b| volume(&thicken(sheet, a, b).expect("a wall").solid);
    let (a, b, both) = (v(front, 0.0), v(0.0, back), v(front, back));
    assert!((a + b - both).abs() < 1e-6 * both, "{a} + {b}, {both}");
    both
}

fn area(sheet: &Solid) -> f64 {
    (0..sheet.faces.len())
        .map(|f| crate::measure::face_properties(sheet, f).unwrap().area)
        .sum()
}

#[test]
fn the_skin_of_a_wing_cut_by_a_slanted_plane_is_thickened() {
    let skin = wing_skin();
    for (lean, keep) in [(0.2, Keep::Back), (-0.7, Keep::Front)] {
        let at = DVec3::new(30.0, 150.0, 0.0);
        let plane = plane_cutter(at, DVec3::new(lean, 1.0, 0.1), &skin).unwrap();
        let part = split(&skin, &plane, keep).unwrap().body;
        thickened_all_ways(&part, 1.0, 0.5);
    }
}

#[test]
fn a_waved_sheet_with_slanted_ends_and_a_bore_is_thickened() {
    let mut s = sheet(DVec2::new(240.0, 90.0), 14.0, 0.0);
    for (x, lean) in [(70.0_f64, 0.4), (-80.0, 0.9)] {
        let normal = DVec3::new(-x.signum(), lean, 0.3);
        let plane = plane_cutter(DVec3::X * x, normal, &s).unwrap();
        s = split(&s, &plane, Keep::Front).unwrap().body;
    }
    let lean = Transform::rotation(DVec3::ZERO, DVec3::X, 0.3).unwrap();
    let drill = cyl([5.0, 4.0, -60.0], 12.0, 140.0).transformed(&lean);
    let round = (0..drill.faces.len())
        .find(|&f| drill.faces[f].plane().is_none())
        .unwrap();
    let round = crate::body::extract_faces(&drill, &[round]).unwrap().sheet;
    let bored = [Keep::Front, Keep::Back]
        .map(|keep| split(&s, &round, keep).unwrap().body)
        .into_iter()
        .max_by(|a, b| area(a).total_cmp(&area(b)))
        .unwrap();
    assert_eq!(bored.faces[0].loops.len(), 2);
    // As much on both sides: what the bend of the sheet adds in front it
    // takes behind.
    let both = thickened_all_ways(&bored, 0.8, 0.8);
    assert!((both / (1.6 * area(&bored)) - 1.0).abs() < 1e-3);
}
