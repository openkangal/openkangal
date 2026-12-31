// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curve from a Table (docs/design/table-curve.md) as a user works with it:
//! a cam out of a file, a measured edge, an outline in a sketch.

use crate::command::{FieldValue, FileRequest};
use crate::doc::FeatureKind;
use crate::session::Session;
use crate::steps::*;
use crate::table_curve::TableCurve;
use glam::DVec3;
use std::f64::consts::TAU;
use std::fmt::Write;

/// A cam of base radius 20 and this lift, a point every 5 degrees, as a
/// program for cams writes it.
fn cam(lift: f64) -> String {
    let mut text = String::from("Cam 3, intake\r\nangle;x;y\r\n");
    for k in 0..72 {
        let a = TAU * k as f64 / 72.0;
        let r = 20.0 + lift * (a - TAU / 2.0).cos().max(0.0).powi(2);
        let line = format!("{};{:.6};{:.6}\r\n", 5 * k, r * a.cos(), r * a.sin());
        text += &line.replace('.', ",");
    }
    text
}

fn data(s: &Session, id: crate::doc::FeatureId) -> &TableCurve {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::TableCurve(x) => x,
        k => panic!("{k:?}"),
    }
}

/// The farthest point of the result towards -X.
fn reach(s: &Session, id: crate::doc::FeatureId) -> f64 {
    let e = &wire(s, id).edges[0];
    (0..=2000)
        .map(|k| -e.curve.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 2000.0).x)
        .fold(0.0, f64::max)
}

#[test]
fn a_cam_from_a_file_is_extruded_and_follows_the_file() {
    let mut s = Session::new();
    assert!(s.run("gsd_table_curve"));
    refused(&mut s, "err_tc_empty");
    s.press("f_tc_open");
    assert_eq!(s.cx.file_request.take(), Some(FileRequest::Import));
    assert!(s.import_file("C:/cams/intake.csv", cam(6.0).as_bytes()));
    // The first columns with numbers are taken; here the first is an angle.
    s.set_field("f_tc_x", whole_number(2));
    s.set_field("f_tc_y", whole_number(3));
    s.set_field("f_tc_z", whole_number(0));
    s.set_field("f_tc_closed", FieldValue::Bool(true));
    let read = s.field_text("f_tc_info");
    assert!(
        read.contains("72 points") && read.contains("2 line"),
        "{read}"
    );
    let curve = ok(&mut s);
    assert_eq!(wire(&s, curve).edges.len(), 1);
    near(reach(&s, curve), 26.0);
    // A wall on it, as on any curve.
    s.click(curve, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(12.0));
    let wall = ok(&mut s);
    // A closed curve is carried in two halves.
    let edges = sheet(&s, wall).edges.len();
    assert_eq!(edges, 6, "two rims and two seams, each rim in halves");

    // The file has another lift: told, then taken by Update.
    let file = "C:/cams/intake.csv";
    assert_eq!(s.linked_files_to_read(true), [file]);
    s.linked_file(file, Some(cam(8.0).as_bytes()));
    assert_eq!(s.notice.take(), Some("note_tc_changed"));
    near(reach(&s, curve), 26.0);
    assert!(s.run("update"));
    assert_eq!(s.linked_files_to_read(false), [file], "Update reads again");
    s.linked_file(file, Some(cam(8.0).as_bytes()));
    assert!(s.linked_files_to_read(false).is_empty());
    near(reach(&s, curve), 28.0);
    assert_eq!(s.cx.build.errors, vec![]);
    // The file is gone: the curve stays.
    assert!(s.run("update"));
    s.linked_file(file, None);
    assert_eq!(s.notice.take(), Some("note_tc_unreadable"));
    near(reach(&s, curve), 28.0);
    let mut opened = Session::new();
    assert!(opened.opened(&s.document_text(), None));
    assert_eq!(opened.cx.doc.state, s.cx.doc.state);
    near(reach(&opened, curve), 28.0);

    // A point changed by hand: the curve is the part's own.
    s.activate(curve);
    let text = s
        .field_text("f_tc_text")
        .replace("-28,000000", "-29,000000");
    s.set_field_text("f_tc_text", &text);
    assert_eq!(ok(&mut s), curve);
    assert_eq!(data(&s, curve).file, None);
    assert!(reach(&s, curve) > 28.9);
}

#[test]
fn a_file_in_a_network_waits_for_update() {
    let mut s = Session::new();
    assert!(s.run("gsd_table_curve"));
    assert!(s.import_file("//server/cams/a.csv", b"0,0\n10,4\n20,0"));
    ok(&mut s);
    let mut opened = Session::new();
    assert!(opened.opened(&s.document_text(), None));
    assert!(opened.linked_files_to_read(true).is_empty());
    assert_eq!(
        opened.notice.take(),
        Some("note_links_waiting"),
        "said once"
    );
    assert!(opened.linked_files_to_read(true).is_empty());
    assert_eq!(opened.notice, None);
    assert!(opened.enabled("update"));
    assert!(opened.run("update"));
    assert_eq!(opened.linked_files_to_read(false), ["//server/cams/a.csv"]);
}

/// The edge of a cover as a measuring machine gives it, in inches: along X,
/// round a right angle at point 41, up along Y; each point a little off.
fn measured() -> String {
    let mut text = String::from("  X        Y        Z\n");
    let shake = |k: usize| ((k * 7919 % 1009) as f64 / 1009.0 - 0.5) * 2.0e-3;
    for k in 0..=80 {
        let (x, y) = match k {
            0..=40 => (k as f64 * 0.1, 0.2 * (k as f64 / 40.0 * TAU / 2.0).sin()),
            _ => (4.0, (k - 40) as f64 * 0.1),
        };
        let off = if k == 40 { 0.0 } else { shake(k) };
        writeln!(text, "{:9.5}{:9.5}{:9.5}", x, y + off, 0.5).unwrap();
    }
    text
}

#[test]
fn a_measured_edge_is_smoothed_between_its_corners() {
    let mut s = Session::new();
    let plane = id_of(&s, "zx plane");
    assert!(s.run("gsd_table_curve"));
    s.click(plane, false);
    s.set_field_text("f_tc_text", &measured());
    s.set_field("f_tc_unit", choice(4));
    s.set_field("f_tc_way", choice(1));
    s.set_field("f_tc_tolerance", FieldValue::Length(0.1));
    s.set_field_text("f_tc_corners", "41, 200");
    refused(&mut s, "err_tc_corner");
    s.set_field_text("f_tc_corners", "41");
    s.set_field("f_tc_scale", FieldValue::Number(2.0));
    s.set_field("f_tc_at_z", FieldValue::Length(5.0));
    let curve = ok(&mut s);
    let solid = wire(&s, curve);
    assert_eq!(solid.edges.len(), 2, "cut at the corner");
    // Inches times two on the plane, the third column along its normal.
    let frame = s.cx.doc.plane(plane).unwrap();
    let at = |x: f64, y: f64, z: f64| {
        frame.origin + (frame.x * x + frame.y * y + frame.normal() * z) * 50.8
    };
    let off = frame.normal() * 5.0;
    let near_vertex = |p: DVec3| solid.vertices.iter().any(|q| q.distance(p) < 1e-6);
    assert!(near_vertex(at(4.0, 0.0, 0.5) + off));
    // Few knots, not one for each point.
    for e in &solid.edges {
        if let kangal_kernel::curve::Curve::Bspline(b) = &e.curve {
            assert!(b.points().len() < 30, "{}", b.points().len());
        }
    }
    round_trip(&mut s, curve);
    // Pulled along X at its start.
    s.activate(curve);
    into_box(&mut s, "f_tc_start");
    let yz = s.cx.doc.state.features.iter().find_map(|f| {
        let p = s.cx.doc.plane(f.id)?;
        (p.normal().cross(frame.x).length() < 1e-9).then_some(f.id)
    });
    s.click(yz.expect("the plane square to it"), false);
    ok(&mut s);
    let first = &wire(&s, curve).edges[0];
    assert!(first.curve.d1(first.t0).angle_between(frame.x) < 1e-6);
}

#[test]
fn an_outline_goes_into_a_sketch_and_the_pad_follows_its_table() {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("a sketch");
    assert!(s.run("sketch_table_curve"));
    // A pentagon of lines, 10 mm to one.
    s.set_field_text("f_tc_text", "x,y\n0,0\n4,0\n4,3\n2,5\n0,3");
    s.set_field("f_tc_way", choice(2));
    s.set_field("f_tc_closed", FieldValue::Bool(true));
    s.set_field("f_tc_unit", choice(2));
    s.set_field("f_tc_at_x", FieldValue::Length(15.0));
    assert_eq!(s.cx.doc.sketch(sketch).unwrap().elements.len(), 0);
    s.ok();
    assert_eq!(s.error, None);
    let elements = s.cx.doc.sketch(sketch).unwrap();
    assert_eq!(elements.elements.len(), 5);
    assert_eq!(elements.links.len(), 5);
    assert!(s.run("exit_sketch"));
    assert_eq!(s.cx.build.errors, vec![]);
    s.click(sketch, false);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    let pad = ok(&mut s);
    let volume = |s: &Session| s.cx.build.shape(pad).expect("the pad").mesh.volume();
    near(volume(&s), (4.0 * 3.0 + 4.0) * 100.0 * 10.0);
    // The point of the roof lifted in the table.
    let table = id_of(&s, "Curve from Table.1");
    assert!(s.cx.doc.feature(table).unwrap().hidden);
    s.activate(table);
    s.set_field_text("f_tc_text", "x,y\n0,0\n4,0\n4,3\n2,7\n0,3");
    ok(&mut s);
    assert_eq!(s.cx.build.errors, vec![]);
    near(volume(&s), (4.0 * 3.0 + 8.0) * 100.0 * 10.0);
    let mut opened = Session::new();
    assert!(opened.opened(&s.document_text(), None));
    assert_eq!(opened.cx.build.errors, vec![]);
}

#[test]
fn a_table_that_cannot_be_read_says_where() {
    let mut s = Session::new();
    assert!(s.run("gsd_table_curve"));
    s.set_field_text("f_tc_text", "x;y\n0;0\n5;1\n9;none\n12;3");
    refused(&mut s, "err_tc_cell");
    let note = s.field_text("f_tc_note");
    assert!(note.contains("4: none"), "{note}");
    assert!(!s.import_file("a.csv", &[0xff, 0xfe, 0x00]));
    assert_eq!(s.notice.take(), Some("err_tc_not_text"));
    s.set_field_text("f_tc_text", "0;0\n5;1\n9;2");
    s.set_field("f_tc_scale", FieldValue::Number(0.0));
    refused(&mut s, "err_tc_scale");
    s.cancel();
}
