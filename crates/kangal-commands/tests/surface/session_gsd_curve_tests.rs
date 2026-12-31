// SPDX-License-Identifier: AGPL-3.0-or-later
//! Helix and 3D Spline of Surface Design, driven through the session
//! like a user: the dialog with its selection boxes, the values, OK, a
//! redefinition, the refusals; helix types, laws and tangents.

use crate::command::{FieldValue, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use glam::DVec3;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::check::check_wire;
use kangal_kernel::wireframe::length;
use std::f64::consts::TAU;

fn last(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

#[track_caller]
fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol * (1.0 + b.abs()), "{a} vs {b}");
}

/// A reference point by coordinates.
fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(s);
    s.click_empty();
    id
}

/// OK, accepted; the new feature.
fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    let id = last(s);
    s.click_empty();
    id
}

/// A reference line through two points.
fn line_through(s: &mut Session, a: DVec3, b: DVec3) -> FeatureId {
    let a = point_at(s, a);
    let b = point_at(s, b);
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("ref_line"));
    ok(s)
}

/// The wire `feature` made, checked.
fn wire(s: &Session, feature: FeatureId) -> &Solid {
    let shape = s.cx.build.shape(feature).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Wire));
    assert_eq!(check_wire(&shape.solid), Ok(()));
    &shape.solid
}

fn wire_length(s: &Session, feature: FeatureId) -> f64 {
    wire(s, feature)
        .edges
        .iter()
        .map(|e| length(&e.curve, e.t0, e.t1))
        .sum()
}

fn ends(s: &Session, feature: FeatureId) -> (DVec3, DVec3) {
    let e = &wire(s, feature).edges[0];
    (e.curve.eval(e.t0), e.curve.eval(e.t1))
}

#[test]
fn a_helix_by_pitch_and_height_both_ways_and_tapered() {
    let mut s = Session::new();
    let axis = line_through(&mut s, DVec3::ZERO, DVec3::Z * 10.0);
    let start = point_at(&mut s, DVec3::new(5.0, 0.0, 0.0));
    assert!(s.run("gsd_helix"));
    s.click(start, false);
    s.click(axis, false);
    s.set_field("f_gsd_pitch", FieldValue::Length(4.0));
    s.set_field("f_gsd_height", FieldValue::Length(20.0));
    let coil = ok(&mut s);
    // Five turns of radius 5 rising 20: length 5·sqrt((2π·5)² + 4²).
    let turn = ((TAU * 5.0).powi(2) + 16.0).sqrt();
    near(wire_length(&s, coil), 5.0 * turn, 1e-4);
    let (a, b) = ends(&s, coil);
    near(a.distance(DVec3::new(5.0, 0.0, 0.0)), 0.0, 1e-6);
    near(b.distance(DVec3::new(5.0, 0.0, 20.0)), 0.0, 1e-6);
    // A quarter turn more pitch-wise: counterclockwise climbs through +y.
    let e = &wire(&s, coil).edges[0];
    let t = e.t0 + (e.t1 - e.t0) / 20.0;
    assert!(e.curve.eval(t).y > 0.0, "counterclockwise about +z");
    // Clockwise: through -y.
    s.activate(coil);
    s.set_field("f_gsd_clockwise", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let e = &wire(&s, coil).edges[0];
    let t = e.t0 + (e.t1 - e.t0) / 20.0;
    assert!(e.curve.eval(t).y < 0.0, "clockwise about +z");
    // Tapered inward: the end radius is 5 - 20·tan(taper).
    s.activate(coil);
    s.set_field("f_gsd_taper", FieldValue::Angle(5f64.to_radians()));
    s.set_field("f_gsd_inward", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let (_, b) = ends(&s, coil);
    near(
        DVec3::new(b.x, b.y, 0.0).length(),
        5.0 - 20.0 * 5f64.to_radians().tan(),
        1e-6,
    );
    // A taper that shrinks the radius to nothing is refused.
    s.activate(coil);
    s.set_field("f_gsd_taper", FieldValue::Angle(30f64.to_radians()));
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();
    // A starting point on the axis is refused.
    let on_axis = point_at(&mut s, DVec3::Z * 3.0);
    assert!(s.run("gsd_helix"));
    s.click(on_axis, false);
    s.click(axis, false);
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();
}

#[test]
fn a_spline_through_points_with_tangents_and_closed() {
    let mut s = Session::new();
    let pts = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(20.0, 10.0, 5.0),
        DVec3::new(40.0, 0.0, 15.0),
        DVec3::new(60.0, -5.0, 10.0),
    ];
    let ids: Vec<FeatureId> = pts.iter().map(|&p| point_at(&mut s, p)).collect();
    let tangent = line_through(&mut s, DVec3::ZERO, DVec3::Z * 10.0);
    assert!(s.run("gsd_spline"));
    for &id in &ids {
        s.click(id, false);
    }
    let open = ok(&mut s);
    let (a, b) = ends(&s, open);
    near(a.distance(pts[0]), 0.0, 1e-6);
    near(b.distance(pts[3]), 0.0, 1e-6);
    // Through every point, longer than the chords.
    let chords: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    assert!(wire_length(&s, open) > chords);
    // A start tangent along +z: the curve leaves the first point upwards.
    s.activate(open);
    s.set_field(
        "f_gsd_start_tangent",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(tangent, false);
    s.ok();
    assert_eq!(s.error, None);
    let e = &wire(&s, open).edges[0];
    let step = e.curve.eval(e.t0 + (e.t1 - e.t0) * 1e-4) - pts[0];
    assert!(step.normalize().z > 0.99, "{step:?}");
    // Closed: the curve ends where it starts.
    s.activate(open);
    s.set_field("f_gsd_close_spline", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let (a, b) = ends(&s, open);
    near(a.distance(b), 0.0, 1e-6);
    // One point is refused.
    assert!(s.run("gsd_spline"));
    s.click(ids[0], false);
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();
}

#[test]
fn helix_types_and_the_s_law_give_their_heights_and_turns() {
    let mut s = Session::new();
    let axis = line_through(&mut s, DVec3::ZERO, DVec3::Z * 10.0);
    let start = point_at(&mut s, DVec3::new(5.0, 0.0, 0.0));
    let turn = |pitch: f64| ((TAU * 5.0).powi(2) + pitch * pitch).sqrt();
    // Pitch and Revolution: 3 turns of pitch 4 rise 12.
    assert!(s.run("gsd_helix"));
    s.click(start, false);
    s.click(axis, false);
    s.set_field(
        "f_gsd_helix_type",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    s.set_field("f_gsd_pitch", FieldValue::Length(4.0));
    s.set_field("f_gsd_revolutions", FieldValue::Number(3.0));
    let coil = ok(&mut s);
    let (_, b) = ends(&s, coil);
    near(b.distance(DVec3::new(5.0, 0.0, 12.0)), 0.0, 1e-6);
    near(wire_length(&s, coil), 3.0 * turn(4.0), 1e-4);
    // Height and Revolution: 4 turns over 20, pitch 5.
    s.activate(coil);
    s.set_field(
        "f_gsd_helix_type",
        FieldValue::Choice {
            options: &[],
            selected: 2,
        },
    );
    s.set_field("f_gsd_height", FieldValue::Length(20.0));
    s.set_field("f_gsd_revolutions", FieldValue::Number(4.0));
    s.ok();
    assert_eq!(s.error, None);
    let (_, b) = ends(&s, coil);
    near(b.distance(DVec3::new(5.0, 0.0, 20.0)), 0.0, 1e-6);
    near(wire_length(&s, coil), 4.0 * turn(5.0), 1e-4);
    // Zero revolutions are refused.
    s.activate(coil);
    s.set_field("f_gsd_revolutions", FieldValue::Number(0.0));
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();
    // Height and Pitch with the S law from pitch 2 to 6 over 20: between
    // the constant coils of pitch 2 and of pitch 6 in length, ending at
    // the height on the radius.
    assert!(s.run("gsd_helix"));
    s.click(start, false);
    s.click(axis, false);
    s.set_field("f_gsd_pitch", FieldValue::Length(2.0));
    s.set_field("f_gsd_height", FieldValue::Length(20.0));
    s.set_field("f_gsd_s_law", FieldValue::Bool(true));
    s.set_field("f_gsd_end_pitch", FieldValue::Length(6.0));
    let law = ok(&mut s);
    let (_, b) = ends(&s, law);
    near(b.z, 20.0, 1e-9);
    near(DVec3::new(b.x, b.y, 0.0).length(), 5.0, 1e-6);
    let l = wire_length(&s, law);
    assert!(l < 10.0 * turn(2.0) && l > 20.0 / 6.0 * turn(6.0), "{l}");
    match &s.cx.doc.feature(law).unwrap().kind {
        FeatureKind::Helix(x) => assert_eq!(x.end_pitch, Some(6.0)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_spline_takes_a_tangent_at_an_inner_point() {
    let mut s = Session::new();
    let pts = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(20.0, 10.0, 0.0),
        DVec3::new(40.0, 0.0, 0.0),
        DVec3::new(60.0, 10.0, 0.0),
    ];
    let ids: Vec<FeatureId> = pts.iter().map(|&p| point_at(&mut s, p)).collect();
    let up = line_through(&mut s, DVec3::ZERO, DVec3::Z * 10.0);
    assert!(s.run("gsd_spline"));
    for &id in &ids {
        s.click(id, false);
    }
    // Point 3 (index 2): a tangent along +z there.
    s.set_field(
        "f_gsd_tangent_point",
        FieldValue::Integer {
            value: 3,
            min: 2,
            max: 3,
        },
    );
    s.set_field(
        "f_gsd_point_tangent",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(up, false);
    let curve = ok(&mut s);
    match &s.cx.doc.feature(curve).unwrap().kind {
        FeatureKind::Spline(x) => {
            assert_eq!(x.tangents.len(), 1);
            assert_eq!(x.tangents[0].point, 2);
        }
        other => panic!("{other:?}"),
    }
    let e = &wire(&s, curve).edges[0];
    let t = e.curve.project_in(pts[2], e.t0, e.t1);
    near(e.curve.eval(t).distance(pts[2]), 0.0, 1e-6);
    let dir = e.curve.d1(t).normalize();
    assert!(dir.z.abs() > 0.999, "{dir:?}");
    // Through every point still.
    for p in pts {
        let t = e.curve.project_in(p, e.t0, e.t1);
        near(e.curve.eval(t).distance(p), 0.0, 1e-6);
    }
    // The redefinition shows it again and keeps it.
    s.activate(curve);
    s.ok();
    assert_eq!(s.error, None);
    match &s.cx.doc.feature(curve).unwrap().kind {
        FeatureKind::Spline(x) => assert_eq!(x.tangents.len(), 1),
        other => panic!("{other:?}"),
    }
}

/// The xy origin plane (a feature).
fn xy_plane(s: &Session) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == "xy plane")
        .expect("the xy plane")
        .id
}

#[test]
fn a_parallel_curve_offsets_a_sketch_profile_in_its_plane() {
    let mut s = Session::new();
    let pts: Vec<FeatureId> = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(40.0, 0.0, 0.0),
        DVec3::new(40.0, 30.0, 0.0),
    ]
    .into_iter()
    .map(|p| point_at(&mut s, p))
    .collect();
    assert!(s.run("gsd_polyline"));
    for &p in &pts {
        s.click(p, false);
    }
    let poly = ok(&mut s);
    let xy = xy_plane(&s);
    // To the left of the travel (inside the turn): trimmed, 35 + 25.
    assert!(s.run("gsd_parallel"));
    s.click(poly, false);
    s.click(xy, false);
    s.set_field("f_gsd_offset", FieldValue::Length(5.0));
    let inner = ok(&mut s);
    near(wire_length(&s, inner), 60.0, 1e-9);
    // Reverse Direction: outside, the corner rounded by a quarter arc.
    s.activate(inner);
    s.set_field("f_gsd_reverse", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    near(
        wire_length(&s, inner),
        70.0 + 2.5 * std::f64::consts::PI,
        1e-9,
    );
    // Moving a point moves the parallel.
    s.activate(pts[2]);
    s.set_field("f_pt_y", FieldValue::Length(50.0));
    s.ok();
    assert_eq!(s.cx.build.error(inner), None);
    near(
        wire_length(&s, inner),
        90.0 + 2.5 * std::f64::consts::PI,
        1e-9,
    );
    // A support the curve is not on is refused.
    assert!(s.run("gsd_parallel"));
    s.click(poly, false);
    let yz =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "yz plane")
            .expect("the yz plane")
            .id;
    s.click(yz, false);
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();
}

/// A part with a coil about a line, a tapered clockwise one, an open
/// spline with a start tangent and a closed spline.
fn curves_part() -> Session {
    let mut s = Session::new();
    let axis = line_through(&mut s, DVec3::ZERO, DVec3::Z * 10.0);
    let start = point_at(&mut s, DVec3::new(8.0, 0.0, 0.0));
    for (clockwise, taper) in [(false, 0.0), (true, 0.08)] {
        assert!(s.run("gsd_helix"));
        s.click(start, false);
        s.click(axis, false);
        s.set_field("f_gsd_pitch", FieldValue::Length(3.0));
        s.set_field("f_gsd_height", FieldValue::Length(12.0));
        s.set_field("f_gsd_clockwise", FieldValue::Bool(clockwise));
        s.set_field("f_gsd_taper", FieldValue::Angle(taper));
        ok(&mut s);
    }
    let ids: Vec<FeatureId> = [
        DVec3::new(0.0, 20.0, 0.0),
        DVec3::new(15.0, 30.0, 6.0),
        DVec3::new(30.0, 20.0, 2.0),
    ]
    .into_iter()
    .map(|p| point_at(&mut s, p))
    .collect();
    for closed in [false, true] {
        assert!(s.run("gsd_spline"));
        for &id in &ids {
            s.click(id, false);
        }
        s.set_field("f_gsd_close_spline", FieldValue::Bool(closed));
        ok(&mut s);
    }
    s.refresh();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.cx.doc.state.name = "helices and splines".into();
    s
}

#[test]
fn a_saved_part_keeps_its_helices_and_splines() {
    let t = curves_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    let count = |f: fn(&FeatureKind) -> bool| {
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|x| f(&x.kind))
            .count()
    };
    assert_eq!(count(|k| matches!(k, FeatureKind::Helix(_))), 2);
    assert_eq!(count(|k| matches!(k, FeatureKind::Spline(_))), 2);
}

/// A part with a helix of each type, one with the S law, a spline with an inner
/// tangent, a parallel curve both ways and a sphere about an axis system.
fn leftovers_part() -> Session {
    let mut s = Session::new();
    let axis = line_through(&mut s, DVec3::ZERO, DVec3::Z * 10.0);
    let start = point_at(&mut s, DVec3::new(6.0, 0.0, 0.0));
    for (kind, law) in [(1usize, None), (2, None), (0, Some(5.0))] {
        assert!(s.run("gsd_helix"));
        s.click(start, false);
        s.click(axis, false);
        s.set_field(
            "f_gsd_helix_type",
            FieldValue::Choice {
                options: &[],
                selected: kind,
            },
        );
        s.set_field("f_gsd_pitch", FieldValue::Length(2.5));
        s.set_field("f_gsd_height", FieldValue::Length(15.0));
        s.set_field("f_gsd_revolutions", FieldValue::Number(4.0));
        if let Some(end) = law {
            s.set_field("f_gsd_s_law", FieldValue::Bool(true));
            s.set_field("f_gsd_end_pitch", FieldValue::Length(end));
        }
        ok(&mut s);
    }
    let ids: Vec<FeatureId> = [
        DVec3::new(0.0, 20.0, 0.0),
        DVec3::new(15.0, 30.0, 0.0),
        DVec3::new(30.0, 20.0, 0.0),
    ]
    .into_iter()
    .map(|p| point_at(&mut s, p))
    .collect();
    assert!(s.run("gsd_spline"));
    for &id in &ids {
        s.click(id, false);
    }
    s.set_field(
        "f_gsd_point_tangent",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(axis, false);
    ok(&mut s);
    let xy = xy_plane(&s);
    assert!(s.run("gsd_polyline"));
    for &id in &ids {
        s.click(id, false);
    }
    let poly = ok(&mut s);
    for reversed in [false, true] {
        assert!(s.run("gsd_parallel"));
        s.click(poly, false);
        s.click(xy, false);
        s.set_field("f_gsd_offset", FieldValue::Length(3.0));
        s.set_field("f_gsd_reverse", FieldValue::Bool(reversed));
        ok(&mut s);
    }
    assert!(s.run("axis_system"));
    s.set_field(
        "f_as_x",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(axis, false);
    let system = ok(&mut s);
    assert!(s.run("gsd_sphere"));
    s.click(start, false);
    s.set_field(
        "f_gsd_axis_system",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(system, false);
    ok(&mut s);
    s.refresh();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.cx.doc.state.name = "curve leftovers".into();
    s
}

#[test]
fn a_saved_part_keeps_its_curve_leftovers() {
    let t = leftovers_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    let count = |f: fn(&FeatureKind) -> bool| {
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|x| f(&x.kind))
            .count()
    };
    assert_eq!(count(|k| matches!(k, FeatureKind::Helix(_))), 3);
    assert_eq!(count(|k| matches!(k, FeatureKind::Parallel(_))), 2);
    assert_eq!(
        count(|k| matches!(k, FeatureKind::Spline(x) if !x.tangents.is_empty())),
        1
    );
    assert_eq!(
        count(|k| matches!(k, FeatureKind::Sphere(x) if x.axis_system.is_some())),
        1
    );
}

/// A Parallel Curve on a curved face, geodesic and Euclidean. The equator arc
/// of a sphere patch moves up the sphere: by an arc of 5 mm (latitude 5/20 rad)
/// or a chord of 5 mm (latitude 2 asin(5/40)).
#[test]
fn a_parallel_curve_on_a_sphere_is_geodesic_or_euclidean() {
    let mut s = Session::new();
    let centre = point_at(&mut s, DVec3::ZERO);
    assert!(s.run("gsd_sphere"));
    s.click(centre, false);
    s.set_field("f_gsd_radius", FieldValue::Length(20.0));
    let sphere = ok(&mut s);
    let pts: Vec<FeatureId> = [
        DVec3::new(0.0, -20.0, 0.0),
        DVec3::new(20.0, 0.0, 0.0),
        DVec3::new(0.0, 20.0, 0.0),
    ]
    .into_iter()
    .map(|p| point_at(&mut s, p))
    .collect();
    assert!(s.run("gsd_circle"));
    s.set_field(
        "f_gsd_circle_type",
        FieldValue::Choice {
            options: &[],
            selected: 2,
        },
    );
    for &p in &pts {
        s.click(p, false);
    }
    let arc = ok(&mut s);
    assert!(s.run("gsd_parallel"));
    s.click(arc, false);
    s.click(sphere, false);
    s.set_field("f_gsd_offset", FieldValue::Length(5.0));
    s.set_field(
        "f_gsd_parallel_mode",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    let geodesic = ok(&mut s);
    let (a, b) = ends(&s, geodesic);
    let z = 20.0 * (5.0f64 / 20.0).sin();
    near(a.z.abs(), z, 1e-3);
    near(b.z.abs(), z, 1e-3);
    // Euclidean: the chord is the distance.
    s.activate(geodesic);
    s.set_field(
        "f_gsd_parallel_mode",
        FieldValue::Choice {
            options: &[],
            selected: 0,
        },
    );
    s.ok();
    assert_eq!(s.error, None);
    let (a, _) = ends(&s, geodesic);
    near(a.z.abs(), 20.0 * (2.0 * (5.0f64 / 40.0).asin()).sin(), 1e-3);
    near(a.length(), 20.0, 1e-3);
}
