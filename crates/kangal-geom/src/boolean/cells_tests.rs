// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{enclosed, imprinted, inner_point};
use crate::body::{extract_faces, surface_patch};
use crate::boolean::split::SplitError;
use crate::brep::Solid;
use crate::geom::{Frame, Plane};
use crate::measure::{sheet_properties, solid_properties};
use crate::primitive::make_box;
use crate::surface::Surface;
use glam::DVec3;

/// A rectangle from `origin` along `x` and `y`.
fn sheet(origin: [f64; 3], x: DVec3, y: DVec3, size: [f64; 2]) -> Solid {
    let plane = Plane {
        origin: DVec3::from_array(origin),
        x,
        y,
    };
    surface_patch(&Surface::Plane(plane), [0.0, size[0]], [0.0, size[1]]).unwrap()
}

fn sizes(s: &Solid) -> Vec<f64> {
    let one = |f| extract_faces(s, &[f]).unwrap().sheet;
    let mut all: Vec<f64> = (0..s.faces.len())
        .map(|f| sheet_properties(&one(f)).unwrap().area)
        .collect();
    all.sort_by(f64::total_cmp);
    all
}

#[test]
fn both_sides_of_a_cut_stay_and_share_it() {
    let plate = sheet([0.0; 3], DVec3::X, DVec3::Y, [30.0, 10.0]);
    let across = sheet([10.0, -1.0, -1.0], DVec3::Y, DVec3::Z, [12.0, 2.0]);
    let two = imprinted(&plate, &across).unwrap();
    assert_eq!(two.faces.len(), 2);
    // Four edges, two of them parted, and the cut.
    assert_eq!((two.edges.len(), two.vertices.len()), (7, 6));
    for (is, wanted) in sizes(&two).iter().zip([100.0, 200.0]) {
        assert!((is - wanted).abs() < 1e-6);
    }
    // From the first cut to the end: it parts the larger cell only, and what
    // of it reaches into the smaller one leaves nothing.
    let along = sheet([9.0, 4.0, -1.0], DVec3::X, DVec3::Z, [22.0, 2.0]);
    let three = imprinted(&two, &along).unwrap();
    for (is, wanted) in sizes(&three).iter().zip([80.0, 100.0, 120.0]) {
        assert!((is - wanted).abs() < 1e-6);
    }
    for f in 0..3 {
        let p = inner_point(&three, f).unwrap();
        assert!(p.z.abs() < 1e-9 && (p.x - 10.0).abs() > 1.0);
    }
}

#[test]
fn a_cutter_beside_the_sheet_is_told() {
    let plate = sheet([0.0; 3], DVec3::X, DVec3::Y, [30.0, 10.0]);
    let beside = sheet([40.0, -1.0, -1.0], DVec3::Y, DVec3::Z, [12.0, 2.0]);
    assert_eq!(imprinted(&plate, &beside), Err(SplitError::NoIntersection));
}

#[test]
fn faces_that_share_their_edges_become_a_solid() {
    let mut a = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let whole = solid_properties(&a).unwrap().volume;
    a.shells.clear();
    a.lumps.clear();
    let made = enclosed(&a).unwrap();
    assert_eq!((made.faces.len(), made.lumps.len()), (6, 1));
    assert!((solid_properties(&made).unwrap().volume - whole).abs() < 1e-9);
    // One face missing: nothing is enclosed.
    a.faces.pop();
    assert!(enclosed(&a).is_err());
}
