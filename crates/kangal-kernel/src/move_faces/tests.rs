// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moved faces against volumes worked out by hand
//! (docs/design/move-face.md §6).

use super::*;
use crate::boolean::subtract;
use crate::curve::Curve;
use crate::fillet::fillet;
use crate::geom::{Frame, Plane};
use crate::measure::solid_properties;
use crate::primitive::{make_box, make_cylinder};
use crate::prism::prism;
use crate::profile::{find_loops, regions, Curve2};
use glam::DVec2;
use std::f64::consts::PI;

fn block() -> Solid {
    make_box(&Frame::WORLD, 100.0, 60.0, 40.0).unwrap()
}

/// A polygon of x and z, 60 deep along y.
fn slab(points: &[[f64; 2]]) -> Solid {
    let n = points.len();
    let lines: Vec<Curve2> = (0..n)
        .map(|i| Curve2::Line {
            a: DVec2::from(points[i]),
            b: DVec2::from(points[(i + 1) % n]),
        })
        .collect();
    let plane = Plane {
        origin: DVec3::new(0.0, 60.0, 0.0),
        x: DVec3::X,
        y: DVec3::Z,
    };
    prism(&plane, &regions(&find_loops(&lines, 1e-9)), 0.0, 60.0).0
}

fn bored(s: &Solid, x: f64, r: f64) -> Solid {
    let frame = Frame {
        origin: DVec3::new(x, 30.0, -5.0),
        ..Frame::WORLD
    };
    let tool = make_cylinder(&frame, r, 100.0).unwrap();
    subtract(s, &tool).unwrap().solid().unwrap().clone()
}

fn volume(s: &Solid) -> f64 {
    check_solid(s).unwrap();
    solid_properties(s).unwrap().volume
}

/// The flat face with the outward normal `n` that holds `p`.
fn flat(s: &Solid, p: [f64; 3], n: DVec3) -> FaceId {
    let p = DVec3::from(p);
    let on = |&f: &FaceId| {
        let face = &s.faces[f];
        face.plane().is_some()
            && face.surface.distance(p) < 1e-9
            && face.normal(face.surface.project(p)).dot(n.normalize()) > 0.999
    };
    (0..s.faces.len()).find(on).unwrap()
}

fn cylinder(s: &Solid) -> FaceId {
    let is = |&f: &FaceId| matches!(s.faces[f].surface, Surface::Cylinder(_));
    (0..s.faces.len()).find(is).unwrap()
}

fn go(s: &Solid, face: FaceId, motion: Motion) -> Result<Moved, MoveError> {
    let spec = MoveSpec {
        faces: vec![face],
        motion,
        smooth: false,
    };
    move_faces(s, &spec)
}

fn gain(s: &Solid, face: FaceId, motion: Motion) -> f64 {
    volume(&go(s, face, motion).unwrap().solid) - volume(s)
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * b.abs().max(1e4), "{a} != {b}");
}

fn turn(origin: [f64; 3], dir: DVec3, degrees: f64) -> Motion {
    Motion::Turn {
        origin: DVec3::from(origin),
        dir,
        angle: degrees.to_radians(),
    }
}

#[test]
fn a_flat_face_goes_out_and_back() {
    let s = block();
    let end = flat(&s, [100.0, 30.0, 20.0], DVec3::X);
    near(gain(&s, end, Motion::Shift(DVec3::X * 5.0)), 12000.0);
    // Only the part square to the face counts.
    near(
        gain(&s, end, Motion::Shift(DVec3::new(5.0, 7.0, 0.0))),
        12000.0,
    );
    let out = go(&s, end, Motion::Shift(DVec3::X * 5.0)).unwrap();
    assert_eq!(out.events, 0);
    // The face across is the same to the last bit.
    let far = flat(&s, [0.0, 30.0, 20.0], -DVec3::X);
    assert_eq!(out.solid.faces[far], s.faces[far]);
    let back = go(&out.solid, end, Motion::Shift(DVec3::X * -5.0)).unwrap();
    for (a, b) in back.solid.vertices.iter().zip(&s.vertices) {
        assert!(a.distance(*b) < 1e-9);
    }
    assert_eq!(
        go(&s, end, Motion::Shift(DVec3::Y)).unwrap_err(),
        MoveError::Nothing
    );
}

#[test]
fn a_flat_face_turns() {
    let s = block();
    let end = flat(&s, [100.0, 30.0, 20.0], DVec3::X);
    // About its lower edge, the upper one goes out.
    near(
        gain(&s, end, turn([100.0, 0.0, 0.0], DVec3::Y, 5.0)),
        4199.455849,
    );
    near(gain(&s, end, turn([100.0, 0.0, 20.0], DVec3::Y, 5.0)), 0.0);
}

#[test]
fn leaning_walls_run_on() {
    let mut s = block();
    for (p, n, dir, deg) in [
        ([100.0, 30.0, 40.0], DVec3::X, DVec3::Y, 10.0),
        ([0.0, 30.0, 40.0], -DVec3::X, DVec3::Y, -10.0),
        ([50.0, 60.0, 40.0], DVec3::Y, DVec3::X, -10.0),
        ([50.0, 0.0, 40.0], -DVec3::Y, DVec3::X, 10.0),
    ] {
        let wall = flat(&s, p, n);
        s = go(&s, wall, turn(p, dir, deg)).unwrap().solid;
    }
    let top = flat(&s, [50.0, 30.0, 40.0], DVec3::Z);
    near(gain(&s, top, Motion::Shift(DVec3::Z * 10.0)), 62862.686630);
}

#[test]
fn a_roof_ends_at_its_ridge() {
    let roof = slab(&[[-40.0, 0.0], [40.0, 0.0], [20.0, 20.0], [-20.0, 20.0]]);
    let top = flat(&roof, [0.0, 30.0, 20.0], DVec3::Z);
    near(gain(&roof, top, Motion::Shift(DVec3::Z * 10.0)), 18000.0);
    match go(&roof, top, Motion::Shift(DVec3::Z * 25.0)) {
        Err(MoveError::UsedUp { reached }) => assert!((reached - 0.8).abs() < 1e-3),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_chamfer_is_used_up_on_the_way() {
    let s = slab(&[
        [0.0, 0.0],
        [100.0, 0.0],
        [100.0, 35.0],
        [95.0, 40.0],
        [0.0, 40.0],
    ]);
    let top = flat(&s, [50.0, 30.0, 40.0], DVec3::Z);
    let out = go(&s, top, Motion::Shift(DVec3::Z * -10.0)).unwrap();
    assert_eq!(out.events, 1);
    near(volume(&out.solid), 100.0 * 60.0 * 30.0);
    assert_eq!(out.solid.faces.len(), 6);
    assert_eq!(out.faces.iter().filter(|f| f.moved).count(), 1);
}

#[test]
fn a_round_follows_its_face() {
    let s = block();
    let edge = |s: &Solid| {
        let on = |p: DVec3| (p.x - 100.0).abs() < 1e-9 && (p.z - 40.0).abs() < 1e-9;
        (0..s.edges.len())
            .find(|&e| {
                let edge = &s.edges[e];
                matches!(edge.curve, Curve::Line(_))
                    && on(s.vertices[edge.start])
                    && on(s.vertices[edge.end])
            })
            .unwrap()
    };
    let round = fillet(&s, &[edge(&s)], 5.0).unwrap().solid;
    let end = flat(&round, [100.0, 30.0, 10.0], DVec3::X);
    let out = go(&round, end, Motion::Shift(DVec3::X * 5.0)).unwrap();
    near(volume(&out.solid) - volume(&round), 12000.0);
    let Surface::Cylinder(c) = &out.solid.faces[cylinder(&out.solid)].surface else {
        unreachable!()
    };
    assert_eq!(c.radius, 5.0);
    // Another size: here the edge is 60 long; hand value 343.362939 for 100
    // from radius 3 to 5.
    let small = fillet(&s, &[edge(&s)], 3.0).unwrap().solid;
    let less = gain(&small, cylinder(&small), Motion::Radius(5.0));
    near(less, -0.6 * 343.362939);
}

#[test]
fn a_bore_takes_another_size_and_place() {
    let plate = make_box(&Frame::WORLD, 100.0, 60.0, 20.0).unwrap();
    let s = bored(&plate, 30.0, 4.0);
    let bore = cylinder(&s);
    near(gain(&s, bore, Motion::Radius(5.0)), -180.0 * PI);
    let five = go(&s, bore, Motion::Radius(5.0)).unwrap().solid;
    near(
        gain(&five, cylinder(&five), Motion::Radius(6.0)),
        -220.0 * PI,
    );
    // A plate that gets thicker by 0.1 for each mm.
    let wedge = slab(&[[0.0, 0.0], [100.0, 0.0], [100.0, 20.0], [0.0, 10.0]]);
    let s = bored(&wedge, 20.0, 5.0);
    near(
        gain(&s, cylinder(&s), Motion::Shift(DVec3::X * 30.0)),
        -235.619449,
    );
    // Out of the plate it does not go.
    let s = bored(&plate, 30.0, 5.0);
    match go(&s, cylinder(&s), Motion::Shift(DVec3::X * 100.0)) {
        Err(MoveError::DoesNotFit { reached, .. }) => assert!((reached - 0.65).abs() < 1e-3),
        other => panic!("{other:?}"),
    }
    // A flat face has no radius.
    let top = flat(&plate, [50.0, 30.0, 20.0], DVec3::Z);
    assert_eq!(
        go(&plate, top, Motion::Radius(5.0)).unwrap_err(),
        MoveError::NotRound { face: top }
    );
}

#[test]
fn bores_alike_are_found() {
    let plate = make_box(&Frame::WORLD, 100.0, 60.0, 20.0).unwrap();
    let s = bored(&bored(&bored(&plate, 20.0, 5.0), 50.0, 5.0), 80.0, 4.0);
    let at = |x: f64| {
        (0..s.faces.len())
            .find(|&f| match &s.faces[f].surface {
                Surface::Cylinder(c) => (c.frame.origin.x - x).abs() < 1e-9,
                _ => false,
            })
            .unwrap()
    };
    assert_eq!(alike(&s, at(20.0)), [at(50.0)]);
    assert!(alike(&s, at(80.0)).is_empty());
}
