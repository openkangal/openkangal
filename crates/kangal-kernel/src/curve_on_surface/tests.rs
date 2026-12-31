// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of parallels on curved supports: values that follow from rolling
//! the support out flat.

use super::*;
use crate::curve::{Circle, Curve, Line};
use crate::geom::Frame;
use crate::surface::{Cylinder, Sphere};
use std::f64::consts::{PI, TAU};

fn equator(range: [f64; 2]) -> Piece {
    let circle = Circle {
        center: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        radius: 10.0,
    };
    (Curve::Circle(circle), range)
}

fn line(a: DVec3, b: DVec3) -> Piece {
    let dir = (b - a).normalize();
    (Curve::Line(Line { origin: a, dir }), [0.0, a.distance(b)])
}

fn cylinder() -> Surface {
    Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 10.0,
    })
}

fn ends(p: &Piece) -> [DVec3; 2] {
    p.1.map(|t| p.0.eval(t))
}

/// Points along pieces.
fn along(pieces: &[Piece]) -> Vec<DVec3> {
    pieces
        .iter()
        .flat_map(|(c, [a, b])| (0..=16).map(move |i| c.eval(a + (b - a) * i as f64 / 16.0)))
        .collect()
}

#[test]
fn parallels_of_a_circle_round_a_cylinder() {
    // The parallels of z = 0 are the circles z = ±5, geodesic or not.
    for geodesic in [true, false] {
        let out = parallel_on_surface(&[equator([0.0, TAU])], &cylinder(), 5.0, geodesic).unwrap();
        assert_eq!(out.len(), 1);
        for p in along(&out) {
            assert!((p.z.abs() - 5.0).abs() < 1e-4, "{p}");
            assert!((p.truncate().length() - 10.0).abs() < 1e-4, "{p}");
        }
    }
}

#[test]
fn geodesic_and_euclidean_parallels_differ_on_a_sphere() {
    let sphere = Surface::Sphere(Sphere {
        frame: Frame::WORLD,
        radius: 10.0,
    });
    let pieces = [equator([0.0, TAU])];
    let at = |geodesic| {
        let out = parallel_on_surface(&pieces, &sphere, 10.0, geodesic).unwrap();
        ends(&out[0])[0].z.abs()
    };
    // Along the surface 10 mm is 1 rad of latitude; a chord of 10 mm is
    // 2 asin(1/2) = 60 degrees.
    let (along, straight) = (at(true), at(false));
    println!("latitude heights: {along} and {straight}");
    assert!((along - 10.0 * 1f64.sin()).abs() < 1e-6);
    assert!((straight - 10.0 * (PI / 3.0).sin()).abs() < 1e-6);
    assert_eq!(
        parallel_on_surface(&pieces, &sphere, 0.0, true).err(),
        Some(WireError::BadValue("distance"))
    );
}

/// An arc of 1 rad round the cylinder, then up along it: rolled out flat a
/// right angle at (10, 0), turning left.
fn bent() -> Vec<Piece> {
    let corner = DVec3::new(10.0 * 1f64.cos(), 10.0 * 1f64.sin(), 0.0);
    vec![equator([0.0, 1.0]), line(corner, corner + 10.0 * DVec3::Z)]
}

/// Rolled out flat: the length round the cylinder and the height.
fn flat(p: DVec3) -> (f64, f64) {
    (10.0 * p.y.atan2(p.x), p.z)
}

#[test]
fn corners_on_a_cylinder_end_where_the_parallels_cross() {
    let support = Support::surface(&cylinder());
    let make = |d, corners| parallel_on(&bent(), &support, d, true, corners).unwrap();
    // Inside: the parallels cross at (8, 2).
    let inside = make(2.0, Corners::Round);
    assert_eq!(inside.len(), 2);
    for p in [ends(&inside[0])[1], ends(&inside[1])[0]] {
        let (x, z) = flat(p);
        println!("inside corner at {x}, {z}");
        assert!((x - 8.0).abs() < 1e-5 && (z - 2.0).abs() < 1e-5);
    }
    // Outside sharp: they go on to (12, -2).
    let sharp = make(-2.0, Corners::Sharp);
    assert_eq!(sharp.len(), 4);
    let (x, z) = flat(ends(&sharp[1])[1]);
    println!("sharp corner at {x}, {z}");
    assert!((x - 12.0).abs() < 1e-5 && (z + 2.0).abs() < 1e-5);
    // Outside round: all points 2 from (10, 0).
    let round = make(-2.0, Corners::Round);
    assert_eq!(round.len(), 3);
    for p in along(&round[1..2]) {
        let (x, z) = flat(p);
        assert!(((x - 10.0).hypot(z) - 2.0).abs() < 1e-3, "{x}, {z}");
    }
}

#[test]
fn a_parallel_goes_on_over_the_edge_of_a_box() {
    // A line on top of a box, 5 from the edge, moved by 8 towards it.
    let solid = crate::primitive::make_box(&Frame::WORLD, 20.0, 20.0, 20.0).unwrap();
    let support = Support::faces((0..solid.faces.len()).map(|f| (&solid, f))).unwrap();
    let source = [line(
        DVec3::new(15.0, 2.0, 20.0),
        DVec3::new(15.0, 18.0, 20.0),
    )];
    for (geodesic, drop) in [(true, 3.0), (false, 39f64.sqrt())] {
        let out = parallel_on(&source, &support, -8.0, geodesic, Corners::Round).unwrap();
        for p in along(&out) {
            assert!((p.x - 20.0).abs() < 1e-5, "{p}");
            assert!((p.z - (20.0 - drop)).abs() < 1e-5, "{p}");
        }
    }
    // The distance back from a point of that parallel.
    for (geodesic, z) in [(true, 17.0), (false, 20.0 - 39f64.sqrt())] {
        let d = distance_through(&source, &support, DVec3::new(20.0, 9.0, z), geodesic).unwrap();
        println!("distance through a point beyond the edge: {d}");
        assert!((d + 8.0).abs() < 1e-5);
    }
}

#[test]
fn what_runs_off_the_support_is_left_out() {
    // Only the top of the box: 4 to the edge is there, 6 is not; a slanted
    // line keeps the part that is.
    let solid = crate::primitive::make_box(&Frame::WORLD, 20.0, 20.0, 20.0).unwrap();
    let top = (0..solid.faces.len())
        .find(|&f| solid.faces[f].plane().is_some_and(|p| p.normal().z > 0.5))
        .unwrap();
    let support = Support::faces([(&solid, top)]).unwrap();
    let source = [line(
        DVec3::new(15.0, 2.0, 20.0),
        DVec3::new(15.0, 18.0, 20.0),
    )];
    assert!(parallel_on(&source, &support, -4.0, true, Corners::Round).is_ok());
    assert_eq!(
        parallel_on(&source, &support, -6.0, true, Corners::Round).err(),
        Some(WireError::BadValue("too_far"))
    );
    let slanted = [line(
        DVec3::new(10.0, 2.0, 20.0),
        DVec3::new(19.0, 18.0, 20.0),
    )];
    let out = parallel_on(&slanted, &support, -3.0, true, Corners::Round).unwrap();
    let end = ends(&out[0])[1];
    println!("the parallel of the slanted line ends at {end}");
    assert!((end.x - 20.0).abs() < 1e-4);
}

/// 30 one way and 20 square to it on a ball: two arcs, one after the other.
#[test]
fn two_lengths_walked_on_a_ball() {
    let ball = Surface::Sphere(Sphere {
        frame: Frame::WORLD,
        radius: 50.0,
    });
    let support = Support::surface(&ball);
    let start = DVec3::Z * 50.0;
    let to = |by| support.walk_two(start, DVec3::X, by, 1e-3).unwrap().point;
    let ((s6, c6), (s4, c4)) = (0.6f64.sin_cos(), 0.4f64.sin_cos());
    let exact = DVec3::new(s6 * c4, s4, c6 * c4) * 50.0;
    assert!(to([30.0, 20.0]).distance(exact) < 1e-3);
    let other = DVec3::new(-s6 * c4, -s4, c6 * c4) * 50.0;
    assert!(to([-30.0, -20.0]).distance(other) < 1e-3);
    // The pole comes back out of its parameters, so to rounding only.
    assert!(to([0.0, 0.0]).distance(start) < 1e-12);
}
