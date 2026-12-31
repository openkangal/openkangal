// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cable Bundle (docs/design/cable-bundles.md), driven like a user: typed
//! points, a pasted list of wires, picked points that move with the part, the
//! files it saves, a refusal in words, save and open.

use crate::command::{FieldValue, FileRequest};
use crate::parts::*;
use crate::session::Session;
use std::f64::consts::PI;

fn cell(s: &mut Session, table: &str, row: usize, column: usize, text: &str) {
    s.set_field_text(&format!("{table}[#{row},#{column}]"), text);
    assert_eq!(s.error, None, "{table} {row} {column} {text}");
}

fn part_volume(s: &Session) -> f64 {
    let body = id(s, "PartBody");
    assert_valid(s, body);
    volume(s, body)
}

fn saved(s: &mut Session, key: &str) -> String {
    s.press(key);
    assert_eq!(s.error, None);
    match s.cx.file_request.take() {
        Some(FileRequest::Export { bytes, .. }) => String::from_utf8(bytes).unwrap(),
        _ => panic!("{key} saves nothing"),
    }
}

/// Points at 0, 100 and 250 on the x axis.
fn started() -> Session {
    let mut s = Session::new();
    s.click_empty();
    run(&mut s, "cable_bundle");
    s.set_field_text("f_cable_points", "Plug;0;0;0\nClip;100;0;0\nLamp;250;0;0");
    s.set_field_text("f_cable_runs", "Plug;Clip\nClip;Lamp");
    assert_eq!(s.error, None);
    s
}

#[test]
fn a_bundle_of_typed_points_and_pasted_wires() {
    let mut s = started();
    s.set_field_text(
        "f_cable_wires",
        "Wire\tFrom\tTo\tDiameter\tMass\nred\tPlug\tLamp\t2\t10\nblue\tPlug\tLamp\t2\t10",
    );
    assert_eq!(s.error, None);
    let sheet = s.sheet("f_cable_wires");
    assert_eq!(sheet.rows.len(), 3);
    // 250 and 30 at both ends.
    assert_eq!(sheet.rows[0].cells[6].text, "310");
    assert_eq!(s.sheet("f_cable_runs").rows[1].cells[8].text, "4");
    assert!(
        saved(&mut s, "f_cable_lengths").contains("red,Plug,Lamp,,2,Plug Clip Lamp,250.0,310.0")
    );
    assert!(saved(&mut s, "f_cable_flat").contains("Lamp"));
    ok(&mut s, "bundle");
    let long = 4.0 * PI * 250.0;
    assert!(rel_close(part_volume(&s), long, 1e-6));
    assert!(rel_close(part_volume(&reopen(&s)), long, 1e-6));
    s.activate(last(&s));
    assert_eq!(s.active_id(), Some("cable_bundle"));
}

/// Two arms of 200 at the end of a run of 300, with corners of 50.
#[test]
fn a_bundle_is_laid_flat_with_round_corners() {
    let mut s = Session::new();
    s.click_empty();
    run(&mut s, "cable_bundle");
    s.set_field_text(
        "f_cable_points",
        "A;0;0;0\nB;300;0;0\nC;300;200;0\nD;300;-200;0",
    );
    s.set_field_text("f_cable_runs", "A;B\nB;C\nB;D");
    for r in 0..3 {
        cell(&mut s, "f_cable_runs", r, 4, "6");
    }
    assert!(!saved(&mut s, "f_cable_flat").contains("<path"));
    s.set_field("f_cable_flat_radius", FieldValue::Length(50.0));
    let round = saved(&mut s, "f_cable_flat");
    assert_eq!(round.matches("A50.000 50.000").count(), 2);
    // Each arm turns by half of 85 degrees, q: along the run it reaches
    // 300 + 50 sin q + (200 - 50 q) cos q, aside 50 (1 - cos q) + (200 - 50 q)
    // sin q. 20 white all round.
    assert!(round.contains("viewBox=\"0 0 493.891 286.395\""), "{round}");
    // 200 of an arm are less than its arc.
    s.set_field("f_cable_flat_radius", FieldValue::Length(300.0));
    s.press("f_cable_flat");
    assert_eq!(s.error, Some("err_cable_flat_short"));
    s.set_field("f_cable_flat_radius", FieldValue::Length(50.0));
    ok(&mut s, "bundle");
    let mut again = reopen(&s);
    let bundle = last(&again);
    again.activate(bundle);
    assert_eq!(saved(&mut again, "f_cable_flat"), round);
}

#[test]
fn a_run_with_slack_is_longer_and_a_short_one_is_refused() {
    let mut s = started();
    cell(&mut s, "f_cable_runs", 0, 4, "3");
    cell(&mut s, "f_cable_runs", 1, 4, "3");
    cell(&mut s, "f_cable_runs", 1, 3, "10 %");
    assert_eq!(s.sheet("f_cable_runs").rows[1].cells[7].text, "165");
    cell(&mut s, "f_cable_runs", 1, 3, "120 mm");
    s.ok();
    assert_eq!(s.error, Some("err_cable_short"));
    s.set_field_text("f_cable_runs[#1,#3]", "loose");
    assert_eq!(s.error, Some("err_cable_form"));
}

#[test]
fn a_wire_without_a_way_is_named() {
    let mut s = started();
    for r in [0, 1] {
        cell(&mut s, "f_cable_runs", r, 4, "3");
    }
    cell(&mut s, "f_cable_points", 3, 0, "Horn");
    cell(&mut s, "f_cable_wires", 0, 3, "1");
    cell(&mut s, "f_cable_wires", 0, 0, "w1");
    cell(&mut s, "f_cable_wires", 0, 1, "Plug");
    cell(&mut s, "f_cable_wires", 0, 2, "Horn");
    let said = s.field_text("f_cable_checks");
    assert!(said.contains("w1: Plug - Horn"), "{said}");
}
