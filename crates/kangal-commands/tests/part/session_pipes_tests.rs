// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pipe Run and Hose (docs/design/pipes.md), driven like a user: typed points,
//! a pasted class, the list of parts, places of a coupling, refusals in words,
//! save and open.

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

/// The material of a round tube.
fn ring(outer: f64, inner: f64) -> f64 {
    PI / 4.0 * (outer * outer - inner * inner)
}

/// Three legs in a pipe 50 by 3 with elbows of 76; invented sizes.
fn run_of_pipe() -> Session {
    let mut s = Session::new();
    s.click_empty();
    run(&mut s, "pipe_run");
    s.set_field_text("f_pipe_points", "0;0;0\n1000;0;0\n1000;600;0\n1000;600;800");
    s.set_field_text(
        "f_pipe_class",
        "Size\tOuter\tWall\tLong\tShort\tFlange\n50\t50\t3\t76\t\t50\n80\t80\t4\t120",
    );
    assert_eq!(s.error, None);
    s
}

fn choose_row(s: &mut Session, table: &str, row: usize) {
    let value = FieldValue::Table {
        rows: 0,
        selected: Some(row),
    };
    s.set_field(table, value);
}

#[test]
fn a_run_of_a_pasted_class_with_its_list_of_parts() {
    let mut s = run_of_pipe();
    choose_row(&mut s, "f_pipe_class", 0);
    flag(&mut s, "f_pipe_flange_first", true);
    s.press("f_pipe_parts");
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no list of parts");
    };
    let list = String::from_utf8(bytes).unwrap();
    for row in ["Pipe,50,,872.0,1", "Pipe,50,,444.0,1", "Weld,50,,,5"] {
        assert!(list.contains(row), "{row}\n{list}");
    }
    ok(&mut s, "pipe run");
    let wanted = ring(50.0, 44.0) * 2334.7610;
    assert!(rel_close(part_volume(&s), wanted, 1e-6));
    assert!(rel_close(part_volume(&reopen(&s)), wanted, 1e-6));
    s.activate(last(&s));
    assert_eq!(s.active_id(), Some("pipe_run"));
}

#[test]
fn another_size_is_looked_up_again() {
    let mut s = run_of_pipe();
    choose_row(&mut s, "f_pipe_class", 1);
    assert!(s.field_text("f_pipe_sum").contains("2 elbows"));
    // The size 80 has no flange.
    flag(&mut s, "f_pipe_flange_last", true);
    s.ok();
    assert_eq!(s.error, Some("err_pipe_no_flange"));
    flag(&mut s, "f_pipe_flange_last", false);
    cell(&mut s, "f_pipe_items", 0, 0, "Valve");
    cell(&mut s, "f_pipe_items", 0, 4, "weld");
    cell(&mut s, "f_pipe_items", 0, 3, "100");
    cell(&mut s, "f_pipe_items", 0, 2, "950");
    s.ok();
    assert_eq!(s.error, Some("err_pipe_item"));
    cell(&mut s, "f_pipe_items", 0, 2, "300");
    ok(&mut s, "with a valve");
}

/// A tray 300 by 60 of 1.5 mm round a corner of 300: 625.5 mm² along
/// 4000 + 2000 - 600 + 150 pi, held every 1.5 m.
#[test]
fn a_cable_tray_with_its_holders() {
    let mut s = Session::new();
    s.click_empty();
    run(&mut s, "pipe_run");
    s.set_field_text("f_pipe_points", "0;0;0\n4000;0;0\n4000;2000;0");
    s.set_field_text(
        "f_pipe_class",
        "Size\tWidth\tSheet\tElbow\n300\t300\t1.5\t300",
    );
    assert_eq!(s.error, None);
    cell(&mut s, "f_pipe_class", 0, 14, "60");
    cell(&mut s, "f_pipe_class", 0, 15, "open");
    length(&mut s, "f_pipe_holders", 1500.0);
    let said = s.field_text("f_pipe_sum");
    assert!(
        said.contains("trays, 1 elbows") && said.contains("4 holders"),
        "{said}"
    );
    ok(&mut s, "tray");
    let wanted = 625.5 * (5400.0 + 150.0 * PI);
    assert!(rel_close(part_volume(&s), wanted, 1e-6));
    assert!(rel_close(part_volume(&reopen(&s)), wanted, 1e-6));
}

#[test]
fn a_hose_between_couplings_that_move() {
    let mut s = Session::new();
    s.click_empty();
    run(&mut s, "hose");
    s.ok();
    assert_eq!(s.error, Some("err_hose_ends"));
    cell(&mut s, "f_hose_ends", 1, 1, "260");
    for end in [0, 1] {
        cell(&mut s, "f_hose_ends", end, 4, "-z");
        cell(&mut s, "f_hose_ends", end, 5, "y");
    }
    length(&mut s, "f_hose_straight", 0.0);
    s.set_field_text("f_hose_places", "200;0;0\n200;0;100");
    assert_eq!(s.error, None);
    let rows = s.sheet("f_hose_places").rows;
    let radius: f64 = rows[1].cells[6].text.parse().unwrap();
    assert!((radius - 84.73).abs() < 0.06, "{radius}");
    assert_eq!(rows[2].cells[8].text.trim_start_matches('-'), "0");
    length(&mut s, "f_hose_least", 85.0);
    let said = s.field_text("f_hose_checks");
    assert!(
        said.contains("place 1") && !said.contains("place 2"),
        "{said}"
    );
    // A radius it keeps in every place: nothing is left to warn of.
    length(&mut s, "f_hose_least", 84.0);
    assert_eq!(s.field_text("f_hose_checks"), "");
    // The place chosen in the table is the one that is shown.
    for place in [1, 0] {
        choose_row(&mut s, "f_hose_places", place);
        let shown = row(&s, "f_hose_places");
        assert!(matches!(shown, FieldValue::Table { selected, .. } if selected == Some(place)));
    }
    ok(&mut s, "hose");
    let wanted = ring(20.0, 12.0) * 500.0;
    assert!(rel_close(part_volume(&s), wanted, 2e-3));
    assert!(rel_close(part_volume(&reopen(&s)), wanted, 2e-3));
    s.activate(last(&s));
    assert_eq!(s.active_id(), Some("hose"));
    length(&mut s, "f_hose_length", 190.0);
    s.ok();
    assert_eq!(s.error, Some("err_hose_short"));
}
