// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use glam::DVec3;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::{make_box, make_cylinder};

/// A plate with a hole of `radius` through its middle.
fn plate(l: f64, w: f64, h: f64, radius: f64) -> Solid {
    let plate = make_box(&Frame::WORLD, l, w, h).unwrap();
    let from = DVec3::new(l / 2.0, w / 2.0, -1.0);
    let hole = make_cylinder(
        &Frame::new(from, DVec3::Z, DVec3::X).unwrap(),
        radius,
        h + 2.0,
    );
    let cut = kangal_geom::boolean::subtract(&plate, &hole.unwrap()).unwrap();
    cut.solid().unwrap().clone()
}

#[test]
fn sizes_are_proposed_from_the_thinnest_wall_and_the_smallest_radius() {
    let p = propose(&plate(200.0, 100.0, 4.0, 3.0)).unwrap();
    assert!((p.wall.unwrap() - 4.0).abs() < 1e-6, "{p:?}");
    assert!((p.radius.unwrap() - 3.0).abs() < 1e-9);
    assert_eq!(p.across, Some(2));
    // A twelfth of the circle of the hole.
    assert!((p.min_size - 1.6).abs() < 0.06, "{p:?}");
    // A thick block keeps the usual size.
    let block = make_box(&Frame::WORLD, 100.0, 80.0, 60.0).unwrap();
    let p = propose(&block).unwrap();
    assert_eq!((p.size, p.across), (MeshSpec::of(&block).size, None));
}

#[test]
fn faces_on_each_other_get_the_smaller_size_of_the_two() {
    let coarse = make_box(&Frame::WORLD, 100.0, 80.0, 60.0).unwrap();
    let fine = make_box(&Frame::WORLD, 100.0, 80.0, 10.0).unwrap();
    let mut bodies = [
        (&coarse, MeshSpec::of_size(12.0)),
        (&fine, MeshSpec::of_size(4.0)),
        (&coarse, MeshSpec::of_size(9.0)),
    ];
    let meet = |a, b, f, g| Meeting {
        bodies: [a, b],
        faces: [vec![f], vec![g]],
    };
    // The third body lies on the same face of the first.
    let meetings = [meet(0, 2, 1, 0), meet(0, 1, 1, 2)];
    match_sizes(&mut bodies, &meetings).unwrap();
    let on = |b: usize, f: usize| bodies[b].1.local_sizes.iter().find(|l| l.0 == f).copied();
    assert_eq!(on(0, 1), Some((1, 4.0)));
    assert_eq!(on(2, 0), Some((0, 4.0)));
    assert_eq!(on(1, 2), None, "the finer one stays as it is");
}

#[test]
fn an_estimate_grows_with_the_cube_of_the_fineness() {
    let s = plate(100.0, 60.0, 20.0, 10.0);
    let at = |h| estimate(&s, &MeshSpec::of_size(h)).unwrap() as f64;
    let ratio = at(2.0) / at(4.0);
    assert!((6.0..10.0).contains(&ratio), "{ratio}");
    assert!(is_too_many(1_000_000) && !is_too_many(100_000));
}

#[test]
fn nothing_rounds_to_nothing() {
    assert_eq!(two_digits(0.0), 0.0);
    assert_eq!(two_digits(1.234), 1.2);
}
