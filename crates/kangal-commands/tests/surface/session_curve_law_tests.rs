// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves driven by formulas, through the session like a user: the Wankel rotor
//! housing with its trochoid bore from a Points Repetition, formulas on point
//! coordinates, a Law on a Parallel Curve, Connect Curve, and a sample.

use crate::command::{FieldValue, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::law::Chain;
use crate::naming::SubRef;
use crate::params::{ParamId, ParamRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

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

#[track_caller]
fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted: {:?}", s.active_id());
    assert!(s.active_id().is_none(), "the dialog closed");
    let id = last(s);
    s.click_empty();
    id
}

fn length(s: &mut Session, name: &str, value: &str) -> ParamId {
    s.add_parameter(crate::params::ParamKind::Length, Some(name), Some(value))
        .unwrap()
}

fn set(s: &mut Session, p: ParamId, value: &str) {
    s.set_parameter(&ParamRef::User(p), value).unwrap();
}

/// The exact volume of the body's solid.
fn volume(s: &Session) -> f64 {
    let shape = s.cx.build.body(s.cx.doc.main_body().unwrap()).unwrap();
    kangal_kernel::measure::solid_mass_properties(&shape.solid)
        .expect("a solid")
        .volume
}

fn chain(s: &Session, f: FeatureId) -> Chain {
    let shape = s.cx.build.shape(f).expect("a result");
    let pieces = shape
        .solid
        .edges
        .iter()
        .map(|e| (e.curve.clone(), [e.t0, e.t1]))
        .collect();
    Chain::new(pieces).expect("one chain")
}

fn points(s: &Session, f: FeatureId) -> Vec<DVec3> {
    s.cx.build.shape(f).expect("points").solid.vertices.clone()
}

const R: f64 = 105.0;
const WIDTH: f64 = 70.0;

/// The area of the epitrochoid `e·e^{3it} + R·e^{it}`: π(R² + 3e²).
fn trochoid_area(e: f64) -> f64 {
    PI * (R * R + 3.0 * e * e)
}

/// R, e, the 72 points of the rotor housing's trochoid, a closed spline
/// through them, its projection in a sketch, a housing pad and the bore.
fn wankel() -> (Session, ParamId, FeatureId, FeatureId) {
    let mut s = Session::new();
    length(&mut s, "R", "105");
    let e = length(&mut s, "e", "15");

    assert!(s.run("gsd_repetition"));
    s.set_field(
        "f_rep_mode",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    s.set_field(
        "f_rep_count",
        FieldValue::Integer {
            value: 72,
            min: 1,
            max: 2000,
        },
    );
    s.set_field_text("f_rep_x", "=e*cos(3*t) + R*cos(t)");
    s.set_field_text("f_rep_y", "=e*sin(3*t) + R*sin(t)");
    let rep = ok(&mut s);
    assert_eq!(points(&s, rep).len(), 72);

    assert!(s.run("gsd_spline"));
    s.click(rep, false);
    s.set_field("f_gsd_close_spline", FieldValue::Bool(true));
    let spline = ok(&mut s);
    let c = chain(&s, spline);
    assert!(c.closed());

    // The housing: a disc of radius 140, 70 wide.
    let xy = id_of(&s, "xy plane");
    assert!(s.run("sketch"));
    s.click(xy, false);
    assert!(s.run("circle"));
    s.point(DVec2::ZERO, 0.0);
    s.point(DVec2::new(140.0, 0.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(WIDTH));
    ok(&mut s);

    // The bore: the trochoid projected into a second sketch.
    assert!(s.run("sketch"));
    s.click(xy, false);
    let sketch = s.cx.active_sketch.unwrap();
    assert!(s.run("project_3d"));
    s.click_sub(spline, SubRef::Edge(0), false);
    let shown = format!("{:?}", s.dialog());
    s.ok();
    assert_eq!(s.error, None);
    let made = s.cx.doc.sketch(sketch).unwrap().elements.len();
    assert_eq!(made, 1, "the trochoid projects: {shown}");
    assert!(s.run("exit_sketch"));
    s.click(sketch, false);
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(WIDTH));
    s.set_field("f_reversed", FieldValue::Bool(true));
    ok(&mut s);
    (s, e, rep, spline)
}

#[track_caller]
fn check_bore(s: &Session, e: f64) {
    assert_eq!(s.cx.build.errors, vec![]);
    let outer = PI * 140.0 * 140.0 * WIDTH;
    let bore = outer - volume(s);
    // 72 points of a cubic spline are within 2e-6 of the area.
    near(bore, trochoid_area(e) * WIDTH, 1e-5);
}

#[test]
fn a_wankel_housing_bore_follows_its_eccentricity() {
    let (mut s, e, rep, spline) = wankel();
    check_bore(&s, 15.0);
    let p = points(&s, rep);
    near(p[0].x, R + 15.0, 1e-9);
    near(p[18].y, R - 15.0, 1e-9);
    set(&mut s, e, "14");
    near(points(&s, rep)[0].x, R + 14.0, 1e-9);
    check_bore(&s, 14.0);
    near(
        chain(&s, spline)
            .at(0.0)
            .0
            .distance(DVec3::new(119.0, 0.0, 0.0)),
        0.0,
        1e-9,
    );
    assert!(s.cx.doc.undo());
    s.rebuild();
    check_bore(&s, 15.0);
    assert!(s.cx.doc.redo());
    s.rebuild();

    // Saved and opened: the formulas and the bore are the same.
    let text = s.cx.doc.to_json_at(None);
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    check_bore(&t, 14.0);
    let e = t.cx.doc.resolve_param("e").unwrap();
    t.set_parameter(&e, "15").unwrap();
    check_bore(&t, 15.0);

    // Redefining shows the formulas by name.
    t.activate(rep);
    assert_eq!(t.field_text("f_rep_x"), "e * cos(3 * t) + R * cos(t)");
    t.cancel();

    // A renamed parameter keeps the formulas; a deleted one marks the
    // points as failed.
    let ParamRef::User(id) = e else {
        panic!("a user parameter");
    };
    t.rename_parameter(id, "ecc").unwrap();
    t.activate(rep);
    assert_eq!(t.field_text("f_rep_x"), "ecc * cos(3 * t) + R * cos(t)");
    t.cancel();
    t.delete_parameter(id).unwrap();
    assert!(t.cx.build.errors.iter().any(|x| x.0 == rep));
}

#[test]
fn a_repetition_refuses_bad_formulas_and_places_points_on_curves() {
    let mut s = Session::new();
    assert!(s.run("gsd_repetition"));
    s.set_field(
        "f_rep_mode",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    s.set_field_text("f_rep_x", "nothing * cos(t)");
    s.set_field_text("f_rep_y", "0");
    s.ok();
    assert!(s.active_id().is_some(), "an unknown name is refused");
    // An angle is not a coordinate.
    s.set_field_text("f_rep_x", "t");
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();

    // On a circle of radius 20: 8 points evenly round it.
    let xy = id_of(&s, "xy plane");
    assert!(s.run("sketch"));
    s.click(xy, false);
    let sketch = s.cx.active_sketch.unwrap();
    assert!(s.run("circle"));
    s.point(DVec2::ZERO, 0.0);
    s.point(DVec2::new(20.0, 0.0), 0.0);
    assert!(s.run("exit_sketch"));
    s.click_empty();
    assert!(s.run("gsd_repetition"));
    s.click(sketch, false);
    s.set_field(
        "f_rep_count",
        FieldValue::Integer {
            value: 8,
            min: 1,
            max: 2000,
        },
    );
    let ring = ok(&mut s);
    let p = points(&s, ring);
    assert_eq!(p.len(), 8);
    for q in &p {
        near(q.length(), 20.0, 1e-9);
    }
    near(p[0].distance(p[1]), 40.0 * (PI / 8.0).sin(), 1e-9);
}

#[test]
fn point_coordinates_take_formulas_and_follow_their_parameters() {
    let mut s = Session::new();
    let w = length(&mut s, "W", "40");

    // A surface-design point.
    assert!(s.run("ref_point"));
    s.set_field_formula("f_pt_x", "W * cos(60deg)").unwrap();
    s.set_field_formula("f_pt_y", "-W").unwrap();
    let point = ok(&mut s);

    // A sketch point placed by coordinates, below zero too.
    let xy = id_of(&s, "xy plane");
    assert!(s.run("sketch"));
    s.click(xy, false);
    let sketch = s.cx.active_sketch.unwrap();
    // The f(x) button is on a point's H and V, not on a circle centre's,
    // which are no parameters.
    assert!(s.run("point_coordinates"));
    assert!(s.field_takes_formula("pc_h"));
    s.cancel();
    assert!(s.run("circle_coordinates"));
    assert!(!s.field_takes_formula("pc_h"));
    s.cancel();
    assert!(s.run("point_coordinates"));
    s.set_field_formula("pc_h", "W / 4").unwrap();
    s.set_field_formula("pc_v", "-W / 2").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    let at = |s: &Session| -> DVec2 {
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .elements
            .iter()
            .find_map(|e| match e.curve {
                SketchEntity::Point { p } => Some(p),
                _ => None,
            })
            .unwrap_or_else(|| {
                panic!(
                    "a sketch point: {:?} {:?}",
                    s.cx.doc.sketch(sketch).unwrap().elements,
                    s.cx.build.errors
                )
            })
    };
    assert_eq!(at(&s), DVec2::new(10.0, -20.0));
    assert!(s.run("exit_sketch"));
    set(&mut s, w, "60");
    assert_eq!(at(&s), DVec2::new(15.0, -30.0));
    let Some(crate::reference::Resolved::Point(p)) = s.cx.build.resolved(point) else {
        panic!("the point: {:?}", s.cx.build.errors);
    };
    near(p.x, 30.0, 1e-9);
    near(p.y, -60.0, 1e-9);
    // The coordinate is a parameter of the Formula dialog.
    let name = format!("{}\\Point.", s.cx.doc.feature(sketch).unwrap().name);
    assert!(s
        .cx
        .doc
        .param_rows()
        .iter()
        .any(|r| r.name.starts_with(&name) && r.relation.is_some()));
}

fn circle_arc(s: &mut Session, centre: FeatureId, radius: f64, start: f64, end: f64) -> FeatureId {
    let xy = id_of(s, "xy plane");
    assert!(s.run("gsd_circle"));
    s.set_field(
        "f_gsd_circle_type",
        FieldValue::Choice {
            options: &[],
            selected: 0,
        },
    );
    s.click(centre, false);
    s.click(xy, false);
    s.set_field("f_gsd_radius", FieldValue::Length(radius));
    s.set_field("f_gsd_whole", FieldValue::Bool(false));
    s.set_field("f_gsd_start", FieldValue::Angle(start));
    s.set_field("f_gsd_end", FieldValue::Angle(end));
    ok(s)
}

fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    ok(s)
}

fn line(s: &mut Session, a: DVec3, b: DVec3) -> FeatureId {
    let a = point_at(s, a);
    let b = point_at(s, b);
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("ref_line"));
    ok(s)
}

#[test]
fn a_parallel_curve_follows_a_law_and_its_parameter() {
    let mut s = Session::new();
    let d = length(&mut s, "D", "8");
    assert!(s.run("know_law"));
    s.ok();
    assert!(s.active_id().is_some(), "no formula yet");
    s.set_field_text("f_law_body", "2mm + D * t");
    let law = ok(&mut s);

    let base = line(&mut s, DVec3::ZERO, DVec3::X * 100.0);
    let xy = id_of(&s, "xy plane");
    assert!(s.run("gsd_parallel"));
    s.click(base, false);
    s.click(xy, false);
    s.click(law, false);
    let curve = ok(&mut s);
    let ends = |s: &Session| {
        let c = chain(s, curve);
        (c.at(0.0).0, c.at(c.length()).0)
    };
    let (a, b) = ends(&s);
    near(a.y.abs(), 2.0, 1e-9);
    near(b.y.abs(), 10.0, 1e-9);
    // Half way along.
    let c = chain(&s, curve);
    near(c.at(c.length() / 2.0).0.y.abs(), 6.0, 1e-4);
    // The same side as a constant offset.
    s.activate(curve);
    s.set_field(
        "f_gsd_law",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    s.set_field("f_gsd_offset", FieldValue::Length(2.0));
    s.ok();
    assert_eq!(s.error, None);
    near(ends(&s).0.y, a.y, 1e-9);
    assert!(s.cx.doc.undo());
    s.rebuild();

    set(&mut s, d, "18");
    near(ends(&s).1.y.abs(), 20.0, 1e-9);
}

#[test]
fn a_connect_curve_keeps_tangency_and_curvature() {
    let mut s = Session::new();
    // A straight run and a quarter circle of radius 30 apart from it.
    let run = line(&mut s, DVec3::new(-60.0, 0.0, 0.0), DVec3::ZERO);
    let centre = point_at(&mut s, DVec3::new(60.0, 70.0, 0.0));
    let arc = circle_arc(&mut s, centre, 30.0, 1.5 * PI, TAU);

    assert!(s.run("gsd_connect"));
    s.click(run, false);
    s.click(arc, false);
    s.set_field(
        "f_connect_continuity2",
        FieldValue::Choice {
            options: &[],
            selected: 2,
        },
    );
    let connect = ok(&mut s);
    let c = chain(&s, connect);
    let (a, at, _) = c.at(0.0);
    near(a.length(), 0.0, 1e-9);
    near(at.normalize().x, 1.0, 1e-9);
    let (b, bt, bk) = c.at(c.length());
    near(b.distance(DVec3::new(60.0, 40.0, 0.0)), 0.0, 1e-9);
    near(bt.normalize().x.abs(), 1.0, 1e-9);
    // Curvature 1/30 towards the circle's centre.
    let t = bt.normalize();
    let kappa = (bk - t * bk.dot(t)) / bt.length_squared();
    near(kappa.y, 1.0 / 30.0, 1e-9);

    // Point continuity on both ends is the straight chord.
    s.activate(connect);
    for key in ["f_connect_continuity1", "f_connect_continuity2"] {
        s.set_field(
            key,
            FieldValue::Choice {
                options: &[],
                selected: 0,
            },
        );
    }
    s.ok();
    assert_eq!(s.error, None);
    near(
        chain(&s, connect).length(),
        DVec3::new(60.0, 40.0, 0.0).length(),
        1e-9,
    );

    // The curves move with their definitions and the connect follows.
    s.activate(centre);
    s.set_field("f_pt_x", FieldValue::Length(80.0));
    s.ok();
    assert_eq!(s.error, None);
    let c = chain(&s, connect);
    near(c.at(c.length()).0.x, 80.0, 1e-9);
}

/// The sample opens with its trochoid, law and connect.
#[test]
fn the_sample_keeps_its_curves() {
    let text = include_str!("../../../kangal-core/tests/samples/curve_laws.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    assert_eq!(s.cx.build.errors, vec![]);
    let count = |pick: fn(&FeatureKind) -> bool| {
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| pick(&f.kind))
            .count()
    };
    assert_eq!(count(|k| matches!(k, FeatureKind::Law(_))), 1);
    assert_eq!(count(|k| matches!(k, FeatureKind::PointRepetition(_))), 1);
    assert_eq!(count(|k| matches!(k, FeatureKind::ConnectCurve(_))), 1);
}
