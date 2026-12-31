// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is measured while a command goes through its range
//! (docs/design/kinematics.md): Distance in Motion, Swept Volume, and the
//! sizes of a gear taken from its wheels.

use super::constraint_tests::{cylinder, face, pick};
use super::joints_tests::rim;
use super::kinematics_tests::{gear_pair, p, row, slider_crank};
use crate::command::{FieldValue, FileRequest};
use crate::doc::FeatureKind;
use crate::kinematics::JointKind;
use crate::product::view_id;
use crate::workspace::Workspace;
use glam::DVec3;
use std::f64::consts::PI;

fn integer(value: i64) -> FieldValue {
    let (min, max) = (1, 1000);
    FieldValue::Integer { value, min, max }
}

fn reading(ws: &Workspace, key: &str) -> f64 {
    match row(ws, key) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{key}: {other:?}"),
    }
}

fn press(ws: &mut Workspace, key: &str) {
    ws.press(key);
    assert!(ws.error.is_none(), "{key}: {:?}", ws.error);
}

#[test]
fn the_piston_and_the_crank_come_nearest_at_half_a_turn() {
    let (mut ws, c) = slider_crank();
    ws.click_empty();
    assert!(ws.run("kin_distance"));
    ws.click(view_id(c[1], 0), false);
    ws.click(view_id(c[3], 0), false);
    // Two turns in four steps: -360, -180, 0, 180, 360 degrees.
    ws.set_field("f_kin_gap_steps", integer(4));
    press(&mut ws, "f_kin_gap_run");
    let chart = ws.chart("f_kin_gap_chart");
    let points = &chart.series[0].points;
    assert_eq!(points.len(), 5);
    // The crank ends 40 from its axis, or 10 the other way; the piston
    // begins 20 before its pin, which is at 130, or 70.
    for (at, want) in points.iter().zip([70.0, 40.0, 70.0, 40.0, 70.0]) {
        assert!((at[1] - want).abs() < 1e-6, "{at:?}");
    }
    assert!((reading(&ws, "f_kin_gap_least") - 40.0).abs() < 1e-6);
    assert!((reading(&ws, "f_kin_gap_at").abs() - PI).abs() < 1e-9);
    press(&mut ws, "f_kin_gap_export");
    let Some(FileRequest::Export { bytes, .. }) = ws.take_file_request() else {
        panic!("a table");
    };
    assert_eq!(String::from_utf8(bytes).unwrap().lines().count(), 6);
    // Another choice: what was found is no longer shown.
    ws.set_field("f_kin_gap_steps", integer(5));
    assert!(row(&ws, "f_kin_gap_least").is_none());
    ws.ok();
}

#[test]
fn a_crank_sweeps_the_disc_its_far_corners_draw() {
    let (mut ws, c) = slider_crank();
    ws.click_empty();
    let before = ws.cx.doc.undo_depth();
    assert!(ws.run("kin_swept"));
    ws.click(view_id(c[1], 0), false);
    ws.set_field("f_kin_swept_steps", integer(72));
    press(&mut ws, "f_kin_swept_run");
    // The bar reaches 40 one way with a half width of 10: a disc of radius
    // sqrt(1700) with the hole of the axis, 5 thick. Its positions lie 10
    // degrees apart, so the rim is a little scalloped.
    let want = PI * (1700.0 - 25.0) * 5.0;
    let volume = reading(&ws, "f_kin_swept_volume");
    assert!((0.95..1.01).contains(&(volume / want)), "{volume} {want}");
    let reach = 1700.0_f64.sqrt();
    let stride = reading(&ws, "f_kin_swept_stride");
    let chord = 2.0 * reach * (5.0_f64.to_radians()).sin();
    assert!((stride - chord).abs() < 1e-6, "{stride} {chord}");
    let Some(FieldValue::ReadingPoint { v: high, .. }) = row(&ws, "f_kin_trace_high") else {
        panic!("the extent");
    };
    assert!(
        (high[0] - reach).abs() < 1.0 && (high[2] - 10.0).abs() < 0.2,
        "{high:?}"
    );
    assert!(ws.preview.is_some());
    press(&mut ws, "f_kin_swept_export");
    assert!(matches!(
        ws.take_file_request(),
        Some(FileRequest::Export {
            extension: "stl",
            ..
        })
    ));
    ws.ok();
    assert_eq!(ws.cx.doc.undo_depth(), before);
}

#[test]
fn a_gear_takes_its_sizes_from_its_wheels() {
    let (mut ws, c) = gear_pair();
    ws.click_empty();
    assert!(ws.run("kin_gear"));
    for (part, r, x) in [(c[1], 20.0, 0.0), (c[2], 50.0, 70.0)] {
        let at = face(&ws, part, cylinder(r, x, 0.0));
        pick(&mut ws, at);
    }
    let size = |ws: &Workspace, key| match row(ws, key) {
        Some(FieldValue::Number(v)) => v,
        other => panic!("{other:?}"),
    };
    assert_eq!(size(&ws, "f_kin_teeth_1"), 20.0);
    assert_eq!(size(&ws, "f_kin_teeth_2"), 50.0);
    // A flat face is no wheel.
    let flat = face(
        &ws,
        c[1],
        super::constraint_tests::plane(glam::DVec3::Z, 10.0),
    );
    ws.click_sub(flat.0, flat.1, false);
    assert_eq!(ws.error, Some("err_kin_wheel"));
    assert_eq!(size(&ws, "f_kin_teeth_1"), 20.0);
    ws.cancel();
    let gears = p(&ws).mechanisms[0].joints.iter();
    assert_eq!(
        gears
            .filter(|j| matches!(j.kind, JointKind::Gear { .. }))
            .count(),
        1
    );
}

/// The pin of the crank, 30 from its axis, seen from the frame over two turns:
/// one circle in the frame, and a slot for a pin of 5 between 25 and 35.
#[test]
fn a_trace_becomes_a_curve_and_a_slot_of_the_part() {
    let (mut ws, c) = slider_crank();
    let frame = p(&ws)
        .component(c[0])
        .unwrap()
        .document()
        .unwrap()
        .to_owned();
    ws.click_empty();
    let before = (ws.cx.doc.undo_depth(), p(&ws).clone());
    assert!(ws.run("kin_trace"));
    let rim = rim(&ws, c[1], DVec3::new(30.0, 0.0, 10.0));
    pick(&mut ws, rim);
    let from = FieldValue::Slot {
        filled: None,
        active: true,
    };
    ws.set_field("f_kin_trace_from", from);
    ws.click(view_id(c[0], 0), false);
    ws.set_field("f_kin_trace_into", FieldValue::Bool(true));
    ws.set_field("f_kin_trace_slot", FieldValue::Bool(true));
    // Wider than the circle: its inner border would turn back.
    ws.set_field("f_kin_trace_pin", FieldValue::Length(31.0));
    ws.ok();
    assert_eq!(ws.error, Some("err_kin_slot_wide"));
    ws.error = None;
    ws.set_field("f_kin_trace_pin", FieldValue::Length(5.0));
    assert!(ws.field_text("f_kin_trace_note").contains("once"));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
    // The product is as it was. It has a step all the same, linked to that of
    // the part: Undo here takes the curves out there.
    assert!(*p(&ws) == before.1);
    assert_eq!(ws.cx.doc.undo_depth(), before.0 + 1);

    let own = ws.documents().into_iter().map(|d| d.id);
    let own: Vec<_> = own
        .filter(|id| ws.document(*id).unwrap().cx.doc.meta.id == frame)
        .collect();
    let s = ws.document(own[0]).unwrap();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let radius = |name: &str| {
        let f = s.cx.doc.state.features.iter().find(|f| f.name == name);
        let FeatureKind::TableCurve(x) = &f.expect(name).kind else {
            panic!("{name}")
        };
        assert!(x.closed);
        let points = x.points().unwrap().points;
        assert!(points.iter().all(|p| (p.z - 10.0).abs() < 1e-6));
        points
            .iter()
            .map(|p| p.truncate().length())
            .fold(0.0, f64::max)
    };
    assert!((radius("Trace.1") - 30.0).abs() < 1e-6);
    let mut borders = [radius("Slot Border.1"), radius("Slot Border.2")];
    borders.sort_by(f64::total_cmp);
    assert!((borders[0] - 25.0).abs() < 1e-3 && (borders[1] - 35.0).abs() < 1e-3);
    assert!(ws.run("undo"));
    let features = &ws.document(own[0]).unwrap().cx.doc.state.features;
    let curve = |f: &crate::doc::Feature| matches!(f.kind, FeatureKind::TableCurve(_));
    assert!(!features.iter().any(curve), "undone together");
}
