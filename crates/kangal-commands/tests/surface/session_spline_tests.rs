// SPDX-License-Identifier: AGPL-3.0-or-later
//! Spline on a surface, its shape at a point and points put in between
//! (docs/design/surface-options.md).

use crate::command::FieldValue;
use crate::doc::{FeatureKind, Reference};
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use glam::DVec2;

#[test]
fn a_spline_lies_on_a_tube() {
    let mut s = Session::new();
    let center = v(0.0, 0.0);
    let circle = SketchEntity::Circle {
        center,
        radius: 20.0,
    };
    let tube = wall(&mut s, "xy plane", &[circle], 60.0);
    let on = |angle: f64, z: f64| p3(20.0 * angle.cos(), 20.0 * angle.sin(), z);
    let points: Vec<_> = [on(0.2, 5.0), on(0.9, 20.0), on(1.6, 25.0), on(2.4, 50.0)]
        .into_iter()
        .map(|p| point_at(&mut s, p))
        .collect();
    assert!(s.run("gsd_spline"));
    for &p in &points {
        s.click(p, false);
    }
    into_box(&mut s, "f_spline_support");
    s.click_sub(tube, crate::naming::SubRef::Face(0), false);
    let spline = ok(&mut s);
    let edges = &wire(&s, spline).edges;
    assert_eq!(edges.len(), 1);
    let e = &edges[0];
    for k in 0..=100 {
        let p = e.curve.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 100.0);
        let r = DVec2::new(p.x, p.y).length();
        assert!((r - 20.0).abs() < 1e-3, "{p} is {r} from the axis");
    }
    round_trip(&mut s, spline);
    // A point beside the tube is refused.
    let beside = point_at(&mut s, p3(30.0, 0.0, 10.0));
    s.activate(spline);
    into_box(&mut s, "f_gsd_points");
    s.click(beside, false);
    refused(&mut s, "err_spline_support_points");
}

#[test]
fn a_point_goes_between_others_and_carries_its_shape() {
    let mut s = Session::new();
    let at = [
        p3(0.0, 0.0, 0.0),
        p3(20.0, 10.0, 0.0),
        p3(60.0, 10.0, 0.0),
        p3(40.0, 0.0, 0.0),
    ];
    let points = at.map(|p| point_at(&mut s, p));
    assert!(s.run("gsd_spline"));
    for &p in &points[..3] {
        s.click(p, false);
    }
    // A radius at the last point, then a point before it.
    s.set_field("f_spline_point", whole_number(3));
    s.set_field("f_spline_radius", FieldValue::Length(30.0));
    s.set_field("f_spline_point", whole_number(2));
    s.set_field("f_spline_insert", choice(1));
    s.click(points[3], false);
    s.set_field("f_spline_tension", FieldValue::Number(1.4));
    let spline = ok(&mut s);
    let FeatureKind::Spline(def) = &s.cx.doc.feature(spline).unwrap().kind else {
        panic!("no spline")
    };
    let order = [points[0], points[1], points[3], points[2]].map(Reference::Plane);
    assert_eq!(def.points, order);
    let shapes: Vec<_> = def
        .shapes
        .iter()
        .map(|x| (x.point, x.tension, x.radius))
        .collect();
    assert_eq!(shapes, [(2, 1.4, None), (3, 1.0, Some(30.0))]);
    let e = &wire(&s, spline).edges[0];
    let (d, dd) = (e.curve.d1(e.t1), e.curve.d2(e.t1));
    let radius = d.length().powi(3) / d.cross(dd).length();
    println!("radius at the end {radius}");
    assert!((radius - 30.0).abs() < 1e-5);
    round_trip(&mut s, spline);
}
