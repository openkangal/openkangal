// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wrapping and developing against closed forms: helices, fans, lengths.

use super::*;
use crate::bspline::{BsplineCurve, Interpolation};
use crate::geom::Frame;
use crate::spline::PlanarSpline;
use crate::surface::{Cone, Cylinder, Sphere};
use std::f64::consts::{PI, TAU};

fn length((curve, [a, b]): &Piece) -> f64 {
    let n = 4000;
    let at = |k: usize| curve.eval(a + (b - a) * k as f64 / n as f64);
    (0..n).map(|k| at(k).distance(at(k + 1))).sum()
}

fn at((curve, [a, b]): &Piece, share: f64) -> DVec3 {
    curve.eval(a + (b - a) * share)
}

fn cylinder(radius: f64) -> Surface {
    let frame = Frame::WORLD;
    Surface::Cylinder(Cylinder { frame, radius })
}

fn cone(half_angle: f64) -> Surface {
    Surface::Cone(Cone {
        frame: Frame::WORLD,
        radius: 20.0,
        half_angle,
    })
}

fn segment(a: DVec2, b: DVec2) -> Piece {
    let line = Line::through(a.extend(0.0), b.extend(0.0));
    (Curve::Line(line), [0.0, a.distance(b)])
}

/// The outline of a cam: a closed spline.
fn cam() -> Piece {
    let points: Vec<DVec3> = (0..9)
        .map(|k| {
            let a = TAU * k as f64 / 9.0;
            DVec3::new((9.0 + 3.0 * a.cos()) * a.cos(), 7.0 * a.sin(), 0.0)
        })
        .collect();
    let closed = Interpolation {
        closed: true,
        ..Interpolation::default()
    };
    let c = BsplineCurve::interpolate(&points, &closed).unwrap();
    let range = c.domain();
    (Curve::Bspline(Arc::new(c)), range)
}

/// Wrapped onto the surface, on it, as long as before, and back again.
fn there_and_back(part: &Piece, on: &Rolled) {
    let wrapped = wrap(std::slice::from_ref(part), &Plane::XY, on).unwrap();
    for k in 0..=100 {
        let p = at(&wrapped[0], k as f64 / 100.0);
        assert!(on.surface.distance(p) < tol::LINEAR);
    }
    let (l, m) = (length(part), length(&wrapped[0]));
    assert!((l - m).abs() < 1e-4 * l, "{l} {m}");
    let back = develop(&wrapped, on, &Plane::XY).unwrap();
    for k in 0..=100 {
        let s = k as f64 / 100.0;
        let (p, q) = (at(part, s), at(&back[0], s));
        assert!(p.distance(q) < 5.0 * tol::LINEAR, "{s}: {p} {q}");
    }
}

#[test]
fn a_slanted_line_becomes_a_helix() {
    let r = 12.0;
    let on = Rolled::new(&cylinder(r), DVec3::X * r, DVec3::Y).unwrap();
    // Three turns, rising 20 on each.
    let line = segment(DVec2::ZERO, DVec2::new(3.0 * TAU * r, 60.0));
    let helix = &wrap(&[line], &Plane::XY, &on).unwrap()[0];
    for k in 0..=300 {
        let s = k as f64 / 300.0;
        let a = 3.0 * TAU * s;
        let exact = DVec3::new(r * a.cos(), r * a.sin(), 60.0 * s);
        assert!(at(helix, s).distance(exact) < tol::LINEAR, "{s}");
    }
}

#[test]
fn lines_along_and_round_a_cylinder_stay_simple() {
    let on = Rolled::new(&cylinder(12.0), DVec3::X * 12.0, DVec3::Y).unwrap();
    let up = segment(DVec2::new(5.0, 0.0), DVec2::new(5.0, 30.0));
    let round = segment(DVec2::new(0.0, 8.0), DVec2::new(20.0, 8.0));
    let made = wrap(&[up, round], &Plane::XY, &on).unwrap();
    assert!(matches!(made[0].0, Curve::Line(_)));
    assert!(matches!(made[1].0, Curve::Circle(_)));
    assert!((made[1].1[1] - 20.0 / 12.0).abs() < 1e-9);
}

#[test]
fn an_outline_goes_there_and_back() {
    for a in [0.4, -0.4, 1.2] {
        let surface = cone(a);
        let start = surface.eval(DVec2::new(5.0, 3.0));
        let up = surface.d1(DVec2::new(5.0, 3.0))[1];
        there_and_back(&cam(), &Rolled::new(&surface, start, up).unwrap());
    }
    let tilted = DVec3::new(0.3, 1.0, 0.4);
    let on = Rolled::new(&cylinder(8.0), DVec3::X * 8.0, tilted).unwrap();
    there_and_back(&cam(), &on);
}

/// A closed row of a cone opens into an arc of its fan.
#[test]
fn a_rim_of_a_cone_opens_into_an_arc() {
    let a = PI / 6.0;
    let surface = cone(a);
    let rim = Circle {
        center: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        radius: 20.0,
    };
    let on = Rolled::new(&surface, DVec3::X * 20.0, DVec3::Y).unwrap();
    let flat = develop(&[(Curve::Circle(rim), [0.0, TAU])], &on, &Plane::XY).unwrap();
    let Curve::Circle(arc) = &flat[0].0 else {
        panic!("{:?}", flat[0].0);
    };
    // The fan's radius is the way to the tip, its opening 2 pi sin a.
    assert!((arc.radius - 20.0 / a.sin()).abs() < 1e-6);
    assert!((flat[0].1[1] - TAU * a.sin()).abs() < 1e-6);
}

#[test]
fn an_outline_on_a_waved_wall() {
    let points: Vec<DVec2> = (0..7)
        .map(|k| DVec2::new(12.0 * k as f64, 6.0 * (1.1 * k as f64).sin()))
        .collect();
    let c = crate::bspline::BsplineCurve2::interpolate(&points, &Interpolation::default());
    let wall = PlanarSpline::new(Frame::WORLD, c.unwrap());
    let whole = wall.curve.length();
    let middle = wall.eval(wall.curve.param_at_length(0.5 * whole, 1e-9));
    let surface = Surface::Extrusion(wall);
    let on = Rolled::new(&surface, middle, DVec3::Z).unwrap();
    there_and_back(&cam(), &on);
    let long = segment(DVec2::ZERO, DVec2::new(0.0, whole));
    let refused = wrap(&[long], &Plane::XY, &on);
    assert_eq!(refused, Err(DevelopError::PastEnd { piece: 0 }));
}

#[test]
fn what_cannot_be_laid_flat_is_refused_by_name() {
    let ball = Surface::Sphere(Sphere {
        frame: Frame::WORLD,
        radius: 10.0,
    });
    let refused = Rolled::new(&ball, DVec3::X * 10.0, DVec3::Y);
    assert_eq!(refused.err(), Some(DevelopError::NotDevelopable));
    let c = cylinder(10.0);
    let off = Rolled::new(&c, DVec3::X * 11.0, DVec3::Y);
    assert_eq!(off.err(), Some(DevelopError::BadPoint));
    let square = Rolled::new(&c, DVec3::X * 10.0, DVec3::X);
    assert_eq!(square.err(), Some(DevelopError::BadDirection));
    // Through the tip of a cone.
    let surface = cone(0.5);
    let start = surface.eval(DVec2::new(0.0, 0.0));
    let on = Rolled::new(&surface, start, DVec3::Y).unwrap();
    let tip = 20.0 / 0.5f64.sin();
    let line = segment(DVec2::ZERO, DVec2::new(0.0, -2.0 * tip));
    let refused = wrap(&[line], &Plane::XY, &on);
    assert_eq!(refused, Err(DevelopError::Tip { piece: 0 }));
}
