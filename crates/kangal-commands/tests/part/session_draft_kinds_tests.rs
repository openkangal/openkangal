// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drafts from a round and with an angle that varies, and a thickness that
//! ignores faces, driven through the session (docs/design/draft_angle.md
//! §1.5, §1.6; docs/design/thickness.md §6a).

use crate::command::FieldValue;
use crate::doc::{DraftKind, FeatureId, FeatureKind};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

/// A block 40 x 30 x 20 whose top edge at `x = 0` has a round of 3.
fn rounded() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.unwrap();
    let p = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]].map(DVec2::from);
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    s.click_empty();
    assert!(s.run("edge_fillet"));
    click_edge(&mut s, [0.0, 15.0, 20.0]);
    s.set_field("f_fillet_radius", FieldValue::Length(3.0));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    s
}

fn click_edge(s: &mut Session, p: [f64; 3]) {
    let shape = &s.cx.build.shapes[0];
    let p = DVec3::from(p);
    let on = |e: &kangal_kernel::brep::Edge| {
        e.eval(e.curve.project_in(p, e.t0, e.t1)).distance(p) < 1e-6
    };
    let e = shape.solid.edges.iter().position(on).expect("an edge");
    let feature = shape.feature;
    s.click_sub_at(feature, SubRef::Edge(e), p, false);
}

/// Clicks the face whose surface passes `p` with the normal `n` there.
fn click_face(s: &mut Session, p: [f64; 3], n: [f64; 3]) {
    let shape = &s.cx.build.shapes[0];
    let (p, n) = (DVec3::from(p), DVec3::from(n).normalize());
    let on = |f: &kangal_kernel::brep::Face| {
        let uv = f.surface.project(p);
        f.surface.eval(uv).distance(p) < 1e-6 && f.normal(uv).dot(n) > 1.0 - 1e-6
    };
    let f = shape.solid.faces.iter().position(on).expect("a face");
    let feature = shape.feature;
    s.click_sub(feature, SubRef::Face(f), false);
}

fn click_round(s: &mut Session) {
    let h = 3.0 - 3.0 * 0.5f64.sqrt();
    click_face(s, [h, 15.0, 20.0 - h], [-1.0, 0.0, 1.0]);
}

fn activate_box(s: &mut Session, key: &str) {
    let empty = FieldValue::Slot {
        filled: None,
        active: true,
    };
    s.set_field(key, empty);
}

fn draft_type(s: &mut Session, selected: usize) {
    let rows = s.dialog().unwrap();
    let row = rows.into_iter().find(|f| f.key == "f_draft_angle_type");
    let Some(FieldValue::Choice { options, .. }) = row.map(|f| f.value) else {
        panic!("no draft type");
    };
    let value = FieldValue::Choice { options, selected };
    s.set_field("f_draft_angle_type", value);
}

fn volume(s: &Session) -> f64 {
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    kangal_kernel::measure::solid_properties(solid)
        .unwrap()
        .volume
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6 * b.abs(), "{a} != {b}");
}

fn kind(s: &Session) -> DraftKind {
    match &s.cx.doc.feature(last(s)).unwrap().kind {
        FeatureKind::DraftAngle(d) => d.kind(),
        k => panic!("not a draft: {k:?}"),
    }
}

#[test]
fn a_wall_is_drafted_from_the_round_above_it() {
    let mut s = rounded();
    assert!(s.run("draft_angle"));
    draft_type(&mut s, 2);
    s.set_field("f_draft_angle_angle", FieldValue::Angle(5f64.to_radians()));
    click_round(&mut s);
    s.ok();
    assert_eq!(s.error, Some("err_draft_angle_no_pulling"));
    activate_box(&mut s, "f_draft_angle_pulling");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(kind(&s), DraftKind::Round);
    let (sin, cos) = 5f64.to_radians().sin_cos();
    // Left of the round's centre: to the foot of the wall, up to where it
    // leaves the round, and the rest of the quarter.
    let foot = (3.0 + 17.0 * sin) / cos;
    let wall = 0.5 * foot * 17.0 + 1.5 * (foot * sin + 17.0 * cos);
    let section = 37.0 * 20.0 + wall + 4.5 * (0.5 * PI - 5f64.to_radians());
    close(volume(&s), 30.0 * section);
    let read = crate::doc::Document::from_json(&s.cx.doc.to_json()).expect("it reads");
    assert_eq!(read.state.features, s.cx.doc.state.features);
}

#[test]
fn a_wall_leans_by_an_angle_per_point() {
    let mut s = rounded();
    let v0 = volume(&s);
    assert!(s.run("draft_angle"));
    draft_type(&mut s, 1);
    s.set_field("f_draft_angle_angle", FieldValue::Angle(2f64.to_radians()));
    activate_box(&mut s, "f_draft_angle_neutral");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    click_face(&mut s, [40.0, 15.0, 10.0], [1.0, 0.0, 0.0]);
    activate_box(&mut s, "f_draft_angle_points");
    click_edge(&mut s, [40.0, 15.0, 0.0]);
    s.set_field(
        "f_draft_angle_point_1",
        FieldValue::Angle(6f64.to_radians()),
    );
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(kind(&s), DraftKind::Variable);
    let names = s.cx.doc.param_rows().into_iter().map(|p| p.name);
    assert_eq!(names.filter(|n| n.contains("PointAngle.")).count(), 1);
    // From an end to the angle in the middle the law is a step whose half is
    // the mean, 4 degrees; at the middle it turns with the second derivative
    // 6 (6 - 2), which takes a hundred and twentieth of itself off that.
    let off = (v0 - volume(&s)) / (30.0 * 200.0);
    let mean = 3.8f64.to_radians().tan();
    assert!((off / mean - 1.0).abs() < 5e-3, "{off} {mean}");
    // Redefined to one angle.
    let id = last(&s);
    s.activate(id);
    draft_type(&mut s, 0);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(kind(&s), DraftKind::Constant);
    close(volume(&s), v0 - 30.0 * 200.0 * 2f64.to_radians().tan());
}

#[test]
fn a_thickness_ignores_a_round() {
    let mut s = rounded();
    assert!(s.run("thickness"));
    s.set_field("f_thickness_value", FieldValue::Length(4.0));
    click_face(&mut s, [20.0, 15.0, 20.0], [0.0, 0.0, 1.0]);
    s.set_more_open(true);
    activate_box(&mut s, "f_thickness_ignored");
    click_round(&mut s);
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), 40.0 * 30.0 * 24.0);
    assert!(s.run("undo"));
    assert!(s.run("redo"));
    close(volume(&s), 40.0 * 30.0 * 24.0);
}
