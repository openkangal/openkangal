// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts for the connection tests, and an assembly of them turned askew so
//! that nothing lies along the axes.

// Each test file uses some of these.
#![allow(dead_code)]

use glam::{DVec2, DVec3};
use kangal_connect::{find, Findings, Options, Placed};
use kangal_geom::boolean;
use kangal_geom::brep::Solid;
use kangal_geom::geom::{Frame, Plane};
use kangal_geom::primitive::{make_box, make_cylinder};
use kangal_geom::profile::{Loop, Region};
use kangal_geom::transform::Transform;
use kangal_kernel::revolve::revolve;
use std::f64::consts::TAU;

pub fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn at(p: DVec3) -> Frame {
    Frame {
        origin: p,
        ..Frame::WORLD
    }
}

/// The box from `p` of size `s`.
pub fn block(p: DVec3, s: DVec3) -> Solid {
    make_box(&at(p), s.x, s.y, s.z).unwrap()
}

/// The upright cylinder from `p`.
pub fn rod(p: DVec3, r: f64, h: f64) -> Solid {
    make_cylinder(&at(p), r, h).unwrap()
}

pub fn cut(a: &Solid, b: &Solid) -> Solid {
    boolean::subtract(a, b).unwrap().solid().unwrap().clone()
}

pub fn joined(a: &Solid, b: &Solid) -> Solid {
    boolean::unite(a, b).unwrap().solid().unwrap().clone()
}

/// `a` with an upright hole of radius `r` through it at `(x, y)`.
pub fn drilled(a: &Solid, x: f64, y: f64, r: f64) -> Solid {
    cut(a, &rod(v(x, y, -500.0), r, 1000.0))
}

/// The outline `(radius, z)`, counter-clockwise, turned about Z.
pub fn turned(outline: &[(f64, f64)]) -> Solid {
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let points: Vec<DVec2> = outline.iter().map(|&(r, z)| DVec2::new(r, z)).collect();
    let region = Region {
        outer: Loop::polygon(points, (0..outline.len()).collect()),
        holes: Vec::new(),
    };
    revolve(&plane, &[region], DVec2::ZERO, DVec2::Y, TAU)
        .unwrap()
        .0
}

/// A ring about Z.
pub fn ring(inner: f64, outer: f64, z0: f64, z1: f64) -> Solid {
    turned(&[(inner, z0), (outer, z0), (outer, z1), (inner, z1)])
}

/// A screw about Z, its head above `z = 0`.
pub fn screw(r: f64, length: f64, head_r: f64, head_h: f64) -> Solid {
    turned(&[
        (0.0, -length),
        (r, -length),
        (r, 0.0),
        (head_r, 0.0),
        (head_r, head_h),
        (0.0, head_h),
    ])
}

/// The assembly's own place in the room.
pub fn askew() -> Transform {
    Transform::rotation(v(3.0, 1.0, 2.0), v(1.0, 2.0, 3.0).normalize(), 0.7)
        .unwrap()
        .then(&Transform::translation(v(11.0, -7.0, 23.0)))
}

/// The parts, each moved by its vector, all askew; ids from 100.
pub fn placed<'a>(parts: &[(&str, &'a Solid, DVec3)]) -> Vec<Placed<'a>> {
    parts
        .iter()
        .enumerate()
        .map(|(k, (name, solid, by))| Placed {
            id: 100 + k as u64,
            name: name.to_string(),
            solid,
            transform: Transform::translation(*by).then(&askew()),
            is_bolt: None,
        })
        .collect()
}

pub fn found(parts: &[(&str, &Solid, DVec3)], tolerance: f64) -> Findings {
    let options = Options {
        tolerance,
        ..Options::default()
    };
    find(&placed(parts), &options).unwrap()
}

/// `a` is `b` within the part `p` of it.
pub fn near(a: f64, b: f64, p: f64) {
    assert!((a - b).abs() <= p * b.abs(), "{a} is not {b}");
}
