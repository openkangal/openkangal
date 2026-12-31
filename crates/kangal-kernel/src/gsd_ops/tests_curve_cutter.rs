// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheets cut along curves drawn on them, against areas worked out by hand.

use super::{curve_cutter, CutAlongError};
use crate::body::extrude_sheet;
use crate::boolean::split::{split, Keep};
use crate::brep::Solid;
use crate::curve::{Circle, Curve, Line};
use crate::geom::{Frame, Plane};
use crate::measure::sheet_properties;
use crate::primitive::make_sphere;
use crate::profile::{Path, Seg};
use crate::wireframe::Piece;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

fn halves(sheet: &Solid, cutter: &Solid) -> [f64; 2] {
    [Keep::Front, Keep::Back].map(|keep| {
        let part = split(sheet, cutter, keep).unwrap().body;
        sheet_properties(&part).unwrap().area
    })
}

/// A quarter of a tube of radius 20 about z, 60 long.
fn quarter() -> Solid {
    let path = Path {
        points: vec![DVec2::new(20.0, 0.0), DVec2::new(0.0, 20.0)],
        segs: vec![Seg::Arc {
            center: DVec2::ZERO,
            radius: 20.0,
            ccw: true,
        }],
        src: vec![0],
        closed: false,
    };
    extrude_sheet(&Plane::XY, &[path], DVec3::Z, 0.0, 60.0)
        .unwrap()
        .0
}

#[test]
fn a_disc_is_cut_out_of_a_ball() {
    // The skin of a ball of radius 50, cut by a circle of radius 30 on it.
    let mut ball = make_sphere(&Frame::WORLD, 50.0).unwrap();
    crate::body::assign_shells(&mut ball);
    let circle = Circle {
        center: DVec3::new(-40.0, 0.0, 0.0),
        x: DVec3::Y,
        y: DVec3::Z,
        radius: 30.0,
    };
    let cutter = curve_cutter(&ball, &[(Curve::Circle(circle), [0.0, TAU])], true).unwrap();
    let [a, b] = halves(&ball, &cutter);
    let whole = 4.0 * PI * 2500.0;
    assert!((a + b - whole).abs() < 1e-5 * whole, "{a} and {b}");
    let disc = a.min(b);
    assert!((disc - TAU * 50.0 * 10.0).abs() < 1e-5 * whole, "{disc}");
}

/// A line along the tube that stops half way is run on to the border.
#[test]
fn a_curve_that_ends_inside_is_run_on() {
    let sheet = quarter();
    let turn = PI / 6.0;
    let at = |z: f64| DVec3::new(20.0 * turn.cos(), 20.0 * turn.sin(), z);
    let short: Piece = (Curve::Line(Line::through(at(10.0), at(35.0))), [0.0, 25.0]);
    let refused = curve_cutter(&sheet, &[short.clone()], false);
    assert_eq!(refused, Err(CutAlongError::EndsInside));
    let cutter = curve_cutter(&sheet, &[short], true).unwrap();
    let [a, b] = halves(&sheet, &cutter);
    let third = 20.0 * turn * 60.0;
    assert!((a.min(b) - third).abs() < 1e-4, "{a} and {b}");
    assert!((a.max(b) - 2.0 * third).abs() < 1e-4, "{a} and {b}");
}

/// An arc round the tube that ends inside goes on round it, not off it.
#[test]
fn a_run_on_follows_the_bend() {
    let sheet = quarter();
    let ring = Circle {
        center: DVec3::new(0.0, 0.0, 20.0),
        x: DVec3::X,
        y: DVec3::Y,
        radius: 20.0,
    };
    let cutter = curve_cutter(&sheet, &[(Curve::Circle(ring), [0.3, 0.9])], true).unwrap();
    let [a, b] = halves(&sheet, &cutter);
    let low = 20.0 * 0.5 * PI * 20.0;
    assert!((a.min(b) - low).abs() < 1e-3, "{a} and {b}");
    assert!((a.max(b) - 2.0 * low).abs() < 1e-3, "{a} and {b}");
}

#[test]
fn a_curve_off_the_surface_and_two_runs_are_refused() {
    let sheet = quarter();
    let line =
        |p: DVec3, q: DVec3| -> Piece { (Curve::Line(Line::through(p, q)), [0.0, p.distance(q)]) };
    // The chord of the quarter: 20 - 20 / sqrt 2 inside the tube.
    let chord = line(DVec3::new(20.0, 0.0, 30.0), DVec3::new(0.0, 20.0, 30.0));
    let made = curve_cutter(&sheet, &[chord], true);
    assert!(matches!(made, Err(CutAlongError::Off { .. })), "{made:?}");
    let up = |a: f64| {
        let at = |z: f64| DVec3::new(20.0 * a.cos(), 20.0 * a.sin(), z);
        line(at(0.0), at(60.0))
    };
    let made = curve_cutter(&sheet, &[up(0.4), up(1.0)], true);
    assert_eq!(made, Err(CutAlongError::Several));
}
