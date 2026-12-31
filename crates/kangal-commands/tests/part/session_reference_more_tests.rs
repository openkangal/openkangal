// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reference elements on round and free shapes (docs/design/features.md §16):
//! the line tangent to two circles, the normal of a curved face, the centre
//! of an ellipse.

use super::reference_tests::{line, ok, p3, point, point_at, sketch_circle, start, v};
use super::rib_tests::{sketch, XY};
use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use kangal_kernel::brep::Surface;

/// The straight part of a belt round two pulleys, then of a crossed one.
#[test]
fn a_belt_runs_tangent_to_two_pulleys() {
    let mut s = Session::new();
    let (large, a) = sketch_circle(&mut s, v(0.0, 0.0), 20.0);
    let (small, b) = sketch_circle(&mut s, v(50.0, 0.0), 8.0);
    start(&mut s, "ref_line", 6);
    s.click_sketch_element(large, a, false);
    s.click_sketch_element(small, b, false);
    let belt = ok(&mut s);
    let length = |s: &Session| {
        let (from, to) = line(s, belt);
        from.distance(to)
    };
    assert!((length(&s) - (2500.0_f64 - 144.0).sqrt()).abs() < 1e-9);
    // Crossed, and 5 and 7 longer at its ends.
    s.activate(belt);
    s.set_field("f_ln_solution", FieldValue::Count(3));
    s.set_field("f_ln_start", FieldValue::Length(5.0));
    s.set_field("f_ln_end", FieldValue::Length(7.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!((length(&s) - (2500.0_f64 - 784.0).sqrt() - 12.0).abs() < 1e-9);
}

/// Two points and no circle: said in words; the point gives way to a circle.
#[test]
fn a_tangent_line_needs_a_circle() {
    let mut s = Session::new();
    let p = point_at(&mut s, p3(13.0, 0.0, 0.0));
    let q = point_at(&mut s, p3(0.0, 1.0, 0.0));
    let (round, circle) = sketch_circle(&mut s, v(0.0, 0.0), 5.0);
    start(&mut s, "ref_line", 6);
    s.click(p, false);
    s.click(q, false);
    s.ok();
    assert_eq!(s.error, Some("err_line_tangent_circle"));
    // The second box is still the active one.
    s.click_sketch_element(round, circle, false);
    let made = ok(&mut s);
    let (from, to) = line(&s, made);
    assert!((from.distance(to) - 12.0).abs() < 1e-9);
}

fn pad(s: &mut Session, curve: SketchEntity, length: f64) -> FeatureId {
    sketch(s, XY, &[curve]);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    s.cx.build.shapes[0].feature
}

/// Through a point beside a shaft, square to its face.
#[test]
fn a_line_is_normal_to_a_cylinder() {
    let mut s = Session::new();
    let shaft = SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius: 10.0,
    };
    let body = pad(&mut s, shaft, 20.0);
    let p = point_at(&mut s, p3(0.0, 30.0, 5.0));
    start(&mut s, "ref_line", 2);
    s.click(p, false);
    let faces = &s.cx.build.shapes[0].solid.faces;
    let round = faces
        .iter()
        .position(|f| matches!(f.surface, Surface::Cylinder(_)));
    s.click_sub(body, SubRef::Face(round.expect("a cylinder")), false);
    let made = ok(&mut s);
    let (from, to) = line(&s, made);
    assert!(from.distance(p3(0.0, 30.0, 5.0)) < 1e-9, "{from}");
    assert!(to.distance(p3(0.0, 80.0, 5.0)) < 1e-9, "{to}");
}

#[test]
fn an_elliptic_edge_has_a_centre() {
    let mut s = Session::new();
    let oval = SketchEntity::Ellipse {
        center: v(7.0, 3.0),
        major: v(12.0, 0.0),
        minor: 5.0,
        arc: None,
    };
    let body = pad(&mut s, oval, 20.0);
    let edges = &s.cx.build.shapes[0].solid.edges;
    let top = edges
        .iter()
        .position(|e| (e.eval(0.5 * (e.t0 + e.t1)).z - 20.0).abs() < 1e-9);
    let top = SubRef::Edge(top.expect("an elliptic edge on top"));
    start(&mut s, "ref_point", 3);
    s.click_sub(body, top, false);
    let centre = ok(&mut s);
    assert!(point(&s, centre).distance(p3(7.0, 3.0, 20.0)) < 1e-9);
}
