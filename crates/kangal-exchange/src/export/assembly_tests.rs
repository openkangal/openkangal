// SPDX-License-Identifier: AGPL-3.0-or-later
//! A product as mesh files: a plate and a sub-product of two pins that is used
//! twice, once turned.

use super::*;
use crate::export::step::{Body as Exact, Product};
use crate::export::tests::block;
use crate::export::{encode as plain, Quality};
use glam::DMat3;

/// `p' = R p + t`, R a turn by `degrees` about z.
fn at(degrees: f64, x: f64, y: f64, z: f64) -> Transform {
    let rot = DMat3::from_rotation_z(degrees.to_radians());
    Transform::from_parts(rot, DVec3::new(x, y, z)).unwrap()
}

fn child(name: &str, product: usize, placement: Transform) -> Occurrence {
    Occurrence {
        name: name.into(),
        product,
        placement,
    }
}

/// Plate 100 x 60 x 10; pins 5 x 5 x 30 at (20, 20, 10) turned by 90 degrees
/// and at (70, 20, 10); the second pair turned by 30 degrees, 200 along x.
pub(in crate::export) fn sample() -> Assembly {
    let part = |number: &str, solid| Product {
        part_number: number.into(),
        bodies: vec![Exact::of("Body", solid)],
        ..Product::default()
    };
    let of = |number: &str, children| Product {
        part_number: number.into(),
        children,
        ..Product::default()
    };
    let model = Model {
        products: vec![
            of(
                "Product",
                vec![
                    child("Plate.1", 1, Transform::identity()),
                    child("Sub.1", 2, Transform::identity()),
                    child("Sub.2", 2, at(30.0, 200.0, 0.0, 0.0)),
                ],
            ),
            part("Plate", block(100.0, 60.0, 10.0)),
            of(
                "Sub",
                vec![
                    child("Pin.1", 3, at(90.0, 20.0, 20.0, 10.0)),
                    child("Pin.2", 3, at(0.0, 70.0, 20.0, 10.0)),
                ],
            ),
            part("Pin", block(5.0, 5.0, 30.0)),
        ],
    };
    Assembly::of(&model, Quality::Normal.tolerance()).unwrap()
}

pub(in crate::export) fn volume(tris: &[[DVec3; 3]]) -> f64 {
    let six = |t: &[DVec3; 3]| t[0].dot(t[1].cross(t[2]));
    tris.iter().map(six).sum::<f64>() / 6.0
}

pub(in crate::export) fn corners(tris: &[[DVec3; 3]]) -> (DVec3, DVec3) {
    let all = || tris.iter().flatten().copied();
    (
        all().fold(DVec3::MAX, DVec3::min),
        all().fold(DVec3::MIN, DVec3::max),
    )
}

/// The boxes of the first and the fourth pin.
pub(in crate::export) const PINS: [[DVec3; 2]; 2] = [
    [DVec3::new(15.0, 20.0, 10.0), DVec3::new(20.0, 25.0, 40.0)],
    [
        DVec3::new(248.121_778, 52.320_508, 10.0),
        DVec3::new(254.951_905, 59.150_635, 40.0),
    ],
];

#[test]
fn every_body_stands_at_its_place_under_the_name_of_its_instance() {
    let whole = sample();
    assert_eq!(whole.counts().unwrap(), [0, 1, 0, 4]);
    let bodies = whole.placed().unwrap();
    let names: Vec<&str> = bodies.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Plate.1",
            "Sub.1\\Pin.1",
            "Sub.1\\Pin.2",
            "Sub.2\\Pin.1",
            "Sub.2\\Pin.2"
        ]
    );
    let tris = |b: &Body| b.mesh.tris.iter().map(|t| t.p).collect::<Vec<_>>();
    let all: Vec<_> = bodies.iter().flat_map(tris).collect();
    assert!((volume(&all) - 63_000.0).abs() < 1e-6);
    for (k, want) in [(1, PINS[0]), (4, PINS[1])] {
        let (lo, hi) = corners(&tris(&bodies[k]));
        assert!(lo.distance(want[0]) < 2e-6, "{lo}");
        assert!(hi.distance(want[1]) < 2e-6, "{hi}");
    }
}

#[test]
fn one_stl_holds_all_and_each_part_has_a_file_of_its_own() {
    let whole = sample();
    let set = ExportSettings::new(Format::StlBinary);
    let one = encode(&whole, &set).unwrap();
    // Twelve triangles a block, five blocks.
    assert_eq!(u32::from_le_bytes(one[80..84].try_into().unwrap()), 60);
    let files = part_files(&whole, &set).unwrap();
    let told: Vec<(&str, usize)> = files.iter().map(|f| (f.name.as_str(), f.count)).collect();
    assert_eq!(told, [("Plate.stl", 1), ("Pin.stl", 4)]);
    assert_eq!(
        files[1].bytes,
        plain(Format::StlBinary, &whole.products[3].bodies)
    );
    let named = encode(&whole, &ExportSettings::new(Format::Obj)).unwrap();
    let named = String::from_utf8(named).unwrap();
    assert_eq!(named.matches("\no ").count(), 5);
    assert!(named.contains("\no Sub.2\\Pin.2\n"), "{named}");
}

#[test]
fn a_product_in_itself_and_an_empty_one_are_refused() {
    let mut whole = sample();
    whole.products[3].children = vec![child("Sub.9", 2, Transform::identity())];
    assert_eq!(whole.placed().unwrap_err(), GltfError::Cycle);
    let empty = Model::part("P", "", Vec::new());
    let tol = Tolerance::default();
    assert_eq!(Assembly::of(&empty, tol).unwrap_err(), GltfError::Empty);
}
