// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves in space (docs/design/surface-options.md §24): springs of several
//! parts, ends that go on from a neighbour, shortest ways, conics, corners of
//! curves that share no plane, one curve of a run.

use crate::command::{FieldValue, Unit};
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use glam::DVec3;
use kangal_kernel::curve::Curve;
use std::f64::consts::PI;

fn line_through(s: &mut Session, a: DVec3, b: DVec3) -> FeatureId {
    let (a, b) = (point_at(s, a), point_at(s, b));
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("ref_line"));
    ok(s)
}

#[track_caller]
fn length(s: &Session, key: &str) -> f64 {
    let rows = s.dialog().expect("a dialog");
    match rows.iter().find(|f| f.key == key).map(|f| f.value) {
        Some(FieldValue::Reading {
            value,
            unit: Unit::Length,
            ..
        }) => value,
        other => panic!("{key}: {other:?}"),
    }
}

#[test]
fn a_pressure_spring_in_five_parts() {
    let mut s = Session::new();
    let start = point_at(&mut s, p3(10.0, 0.0, 0.0));
    let axis = line_through(&mut s, DVec3::ZERO, DVec3::Z * 50.0);
    assert!(s.run("gsd_helix"));
    s.click(start, false);
    s.click(axis, false);
    s.set_field("f_gsd_helix_type", choice(3));
    s.set_field("f_helix_part", whole_number(3));
    s.set_field("f_helix_part_pitch", FieldValue::Length(10.0));
    s.set_field("f_helix_part_end_pitch", FieldValue::Length(10.0));
    s.set_field("f_helix_part", whole_number(2));
    s.set_field("f_helix_part_end_pitch", FieldValue::Length(10.0));
    s.set_field("f_helix_part", whole_number(4));
    s.set_field("f_helix_part_pitch", FieldValue::Length(10.0));
    // The turns at rest follow the wire: 2 times 1.01.
    let rise = 2.0 * 2.02 + 60.0 + 0.5 * (2.02 + 10.0);
    near(length(&s, "f_helix_rise"), rise);
    let spring = ok(&mut s);
    let e = &wire(&s, spring).edges[0];
    near(e.eval(e.t1).z, rise);
    round_trip(&mut s, spring);
    // On a cone drawn beside the axis: from 10 out to 17.
    let side = line_through(&mut s, p3(10.0, 0.0, 0.0), p3(17.0, 0.0, 70.0 + 0.5));
    s.activate(spring);
    into_box(&mut s, "f_helix_profile");
    s.click(side, false);
    let _ = ok(&mut s);
    let e = &wire(&s, spring).edges[0];
    let end = e.eval(e.t1);
    let want = 10.0 + 7.0 * rise / 70.5;
    assert!((end.x.hypot(end.y) - want).abs() < 1e-5, "{end}");
    // One that is too short is refused.
    let short = line_through(&mut s, p3(10.0, 0.0, 0.0), p3(12.0, 0.0, 20.0));
    s.activate(spring);
    into_box(&mut s, "f_helix_profile");
    s.click(short, false);
    refused(&mut s, "err_helix_profile_short");
}

#[test]
fn a_spline_goes_on_from_its_neighbour() {
    let mut s = Session::new();
    // A quarter of a circle of 20 that ends at (20, 0) going along -y.
    let arc = SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(20.0, 0.0),
        end: v(0.0, 20.0),
    };
    let arc = sketch_on(&mut s, "xy plane", &[arc]);
    let at = [
        p3(20.0, 0.0, 0.0),
        p3(25.0, -20.0, 5.0),
        p3(40.0, -30.0, 10.0),
    ];
    let points = at.map(|p| point_at(&mut s, p));
    assert!(s.run("gsd_spline"));
    for p in points {
        s.click(p, false);
    }
    s.set_field("f_spline_start_as", choice(2));
    s.click(arc, false);
    let spline = ok(&mut s);
    let e = &wire(&s, spline).edges[0];
    let (d, dd) = (e.curve.d1(e.t0), e.curve.d2(e.t0));
    let along = d.normalize();
    assert!(along.distance(-DVec3::Y) < 1e-9, "{along}");
    let bend = (dd - along * dd.dot(along)) / d.length_squared();
    assert!(bend.distance(-DVec3::X / 20.0) < 1e-9, "{bend}");
    for p in at {
        assert!(e.curve.distance(p) < 1e-6, "still through {p}");
    }
    round_trip(&mut s, spline);
    // A curve that ends elsewhere is refused.
    let far = line_through(&mut s, p3(0.0, 0.0, 50.0), p3(10.0, 0.0, 50.0));
    s.activate(spline);
    into_box(&mut s, "f_spline_start_curve");
    s.click(far, false);
    refused(&mut s, "err_spline_apart");
}

#[test]
fn points_hold_a_curve_or_make_a_conic() {
    let mut s = Session::new();
    let at = [p3(0.0, 0.0, 0.0), p3(30.0, 40.0, 0.0), p3(80.0, 0.0, 0.0)];
    let points = at.map(|p| point_at(&mut s, p));
    assert!(s.run("gsd_spline"));
    for p in points {
        s.click(p, false);
    }
    s.set_field("f_spline_way", choice(1));
    let control = ok(&mut s);
    // Degree 2 with three points: a parabola, a quarter of each end.
    let e = &wire(&s, control).edges[0];
    let mid = 0.25 * at[0] + 0.5 * at[1] + 0.25 * at[2];
    assert!(e.curve.distance(mid) < 1e-9);
    s.activate(control);
    s.set_field("f_spline_way", choice(3));
    s.set_field("f_spline_parameter", FieldValue::Number(1.7 / 2.7));
    let _ = ok(&mut s);
    let e = &wire(&s, control).edges[0];
    let mid = (at[0] + 3.4 * at[1] + at[2]) / 5.4;
    assert!(e.curve.distance(mid) < 1e-9);
    round_trip_of_edit(&mut s, control);
    let more = point_at(&mut s, p3(100.0, 10.0, 0.0));
    s.activate(control);
    s.click(more, false);
    refused(&mut s, "err_spline_conic_points");
}

#[test]
fn the_shortest_way_round_a_tube() {
    let mut s = Session::new();
    let circle = SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius: 20.0,
    };
    let tube = wall(&mut s, "xy plane", &[circle], 60.0);
    let a = point_at(&mut s, p3(20.0, 0.0, 10.0));
    let b = point_at(&mut s, p3(0.0, 20.0, 40.0));
    assert!(s.run("gsd_spline"));
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_spline_way", choice(2));
    into_box(&mut s, "f_spline_face");
    s.click_sub(tube, SubRef::Face(0), false);
    let way = ok(&mut s);
    let long = wire_length(&s, way);
    assert!((long - (10.0 * PI).hypot(30.0)).abs() < 2e-3, "{long}");
    round_trip(&mut s, way);
}

#[test]
fn a_corner_in_space_tells_its_least_radius() {
    let mut s = Session::new();
    let a = line_through(&mut s, p3(-50.0, 0.0, 0.0), DVec3::ZERO);
    let b = line_through(&mut s, p3(0.0, 0.0, 10.0), p3(0.0, 50.0, 10.0));
    let up = line_through(&mut s, p3(90.0, 0.0, 0.0), p3(90.0, 0.0, 10.0));
    assert!(s.run("gsd_corner"));
    s.click(a, false);
    into_box(&mut s, "f_corner_second");
    s.click(b, false);
    s.set_field("f_corner_radius", FieldValue::Length(10.0));
    refused(&mut s, "err_corner_plane");
    into_box(&mut s, "f_corner_seen");
    s.click(up, false);
    let least = length(&s, "f_corner_least_tight");
    assert!((least - 3.803297).abs() < 1e-3, "{least}");
    let corner = ok(&mut s);
    assert_eq!(wire(&s, corner).edges.len(), 3);
    let long = wire_length(&s, corner);
    assert!((long - (80.0 + 19.036379)).abs() < 1e-2, "{long}");
    round_trip(&mut s, corner);
}

#[test]
fn a_corner_whose_bend_grows_evenly() {
    let mut s = Session::new();
    let bent = run_of_lines(&[v(-50.0, 0.0), v(0.0, 0.0), v(0.0, 40.0)]);
    let sketch = sketch_on(&mut s, "xy plane", &bent);
    assert!(s.run("gsd_corner"));
    s.click(sketch, false);
    s.set_field("f_corner_radius", FieldValue::Length(10.0));
    s.set_field("f_corner_soft", FieldValue::Bool(true));
    let corner = ok(&mut s);
    let edges = &wire(&s, corner).edges;
    assert_eq!(edges.len(), 3);
    let e = &edges[1];
    let bend = |t: f64| {
        let (d, dd) = (e.curve.d1(t), e.curve.d2(t));
        d.cross(dd).length() / d.length().powi(3)
    };
    assert!(bend(e.t0) < 1e-6 && bend(e.t1) < 1e-6);
    near(bend(0.5 * (e.t0 + e.t1)), 0.1);
    // 10 / 0.559333 of each leg is used up.
    near(edges[0].eval(edges[0].t1).distance(DVec3::ZERO), 17.878437);
    round_trip(&mut s, corner);
    s.activate(corner);
    s.set_field("f_corner_radius", FieldValue::Length(30.0));
    refused(&mut s, "err_corner_fit");
}

#[test]
fn a_run_of_pieces_becomes_one_curve() {
    let mut s = Session::new();
    let on = |k: usize| 30.0 * glam::DVec2::from_angle(0.4 * k as f64);
    let pieces: Vec<SketchEntity> = (0..6)
        .map(|k| SketchEntity::Arc {
            center: v(0.0, 0.0),
            start: on(k),
            end: on(k + 1),
        })
        .collect();
    let run = sketch_on(&mut s, "xy plane", &pieces);
    assert!(s.run("gsd_curve_smooth"));
    s.click(run, false);
    s.set_field("f_smooth_way", choice(2));
    let one = ok(&mut s);
    let edges = &wire(&s, one).edges;
    assert_eq!(edges.len(), 1);
    let Curve::Circle(c) = &edges[0].curve else {
        panic!("an arc: {:?}", edges[0].curve)
    };
    near(c.radius, 30.0);
    near(wire_length(&s, one), 30.0 * 2.4);
    round_trip(&mut s, one);
}
