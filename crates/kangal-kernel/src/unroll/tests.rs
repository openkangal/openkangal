// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheets that unroll between circles, an ellipse and a rectangle, against
//! known lines and areas.

use super::*;
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::gsd_surface::chain;
use crate::surface::Surface;
use crate::tess::tessellate_with;
use glam::DVec3;
use std::f64::consts::{PI, TAU};

fn circle(radius: f64, z: f64) -> Chain {
    let c = Curve::Circle(Circle {
        center: DVec3::Z * z,
        x: DVec3::X,
        y: DVec3::Y,
        radius,
    });
    chain(&[(c, [0.0, TAU])]).unwrap()
}

fn polygon(points: &[DVec3]) -> Chain {
    let n = points.len();
    let pieces: Vec<_> = (0..n)
        .map(|k| {
            let (a, b) = (points[k], points[(k + 1) % n]);
            (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
        })
        .collect();
    chain(&pieces).unwrap()
}

fn area(s: &Solid) -> f64 {
    let m = tessellate_with(s, 720);
    m.tris
        .iter()
        .map(|t| t.p)
        .map(|[a, b, c]| 0.5 * (b - a).cross(c - a).length())
        .sum()
}

#[test]
fn a_circle_and_an_ellipse_are_joined_where_their_tangents_agree() {
    let e = Curve::Ellipse(Ellipse {
        center: DVec3::Z * 50.0,
        x: DVec3::X,
        y: DVec3::Y,
        a: 30.0,
        b: 15.0,
    });
    let e = chain(&[(e, [0.0, TAU])]).unwrap();
    let made = unrolled(&circle(40.0, 0.0), &e, Unrolled::Smooth).unwrap();
    assert!(made.turn < 1e-8, "{}", made.turn);
    for f in &made.sheet.faces {
        let Surface::Bspline(s) = &f.surface else {
            panic!("no part of it is flat");
        };
        let [[a, b], _] = s.domain();
        for k in 0..=20 {
            let u = a + (b - a) * f64::from(k) / 20.0;
            let (p, q) = (s.eval([u, 0.0].into()), s.eval([u, 1.0].into()));
            // tan t = 0.5 tan s
            let (sn, cs) = (p.y / 40.0, p.x / 40.0);
            let (tn, tc) = (q.y / 15.0, q.x / 30.0);
            assert!((tn * cs - 0.5 * sn * tc).abs() < 1e-6, "{p} {q}");
        }
    }
    let total = area(&made.sheet);
    assert!((total - 4.0 * 2650.35).abs() < 2.0, "{total}");
}

#[test]
fn a_cone_between_two_circles() {
    let made = unrolled(&circle(40.0, 0.0), &circle(20.0, 50.0), Unrolled::Smooth).unwrap();
    let total = area(&made.sheet);
    assert!((total - PI * 60.0 * 53.8516).abs() < 2.0, "{total}");
}

/// Four flat triangles on the sides of the rectangle, four cones at its
/// corners.
#[test]
fn from_a_rectangle_to_a_circle() {
    let r = polygon(&[
        DVec3::new(-50.0, -30.0, 0.0),
        DVec3::new(50.0, -30.0, 0.0),
        DVec3::new(50.0, 30.0, 0.0),
        DVec3::new(-50.0, 30.0, 0.0),
    ]);
    let made = unrolled(&r, &circle(25.0, 80.0), Unrolled::Smooth).unwrap();
    let flat = |s: &&crate::brep::Face| matches!(s.surface, Surface::Plane(_));
    assert_eq!(made.sheet.faces.iter().filter(flat).count(), 4);
    assert!(made.turn < TURN);
    // The flat ones reach the circle where it runs along their side.
    for p in [[25.0, 0.0], [0.0, 25.0], [-25.0, 0.0], [0.0, -25.0]] {
        let p = DVec3::new(p[0], p[1], 80.0);
        let near = |v: &&DVec3| v.distance(p) < 1e-6;
        assert_eq!(made.sheet.vertices.iter().filter(near).count(), 1, "{p}");
    }
    let folded = unrolled(&r, &circle(25.0, 80.0), Unrolled::Folded(16)).unwrap();
    assert!(folded
        .sheet
        .faces
        .iter()
        .all(|f| matches!(f.surface, Surface::Plane(_))));
    assert_eq!(folded.folds.len(), folded.sheet.faces.len());
}

#[test]
fn an_open_and_a_closed_curve_have_no_sheet() {
    let line = Curve::Line(Line::through(DVec3::ZERO, DVec3::X));
    let line = chain(&[(line, [0.0, 10.0])]).unwrap();
    assert!(matches!(
        unrolled(&line, &circle(5.0, 5.0), Unrolled::Smooth),
        Err(SurfError::OpenAndClosed)
    ));
    let flat = unrolled(
        &line,
        &polygon_open(DVec3::Y * 5.0, DVec3::new(10.0, 5.0, 0.0)),
        Unrolled::Smooth,
    )
    .unwrap();
    assert_eq!(flat.sheet.faces.len(), 1);
    assert!((area(&flat.sheet) - 50.0).abs() < 1e-9);
}

fn polygon_open(a: DVec3, b: DVec3) -> Chain {
    chain(&[(Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])]).unwrap()
}
