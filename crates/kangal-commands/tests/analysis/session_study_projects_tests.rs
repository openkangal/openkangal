// SPDX-License-Identifier: AGPL-3.0-or-later
//! Work with several studies (docs/design/study-projects.md): a template's
//! form gives the number of the study it was made from, two studies made
//! alike show no difference, and a report is written by itself after a run.

use crate::bars::{analysis_of, clamp, push_down, Made};
use crate::command::{FieldValue, FileRequest};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use std::time::Duration;

const FORCE: &str = "Force at the end";

/// A clamped bar under 100 N at its free end, computed.
fn case() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    compute(&mut ws);
    ws
}

fn compute(ws: &mut Workspace) {
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    // On the page of a study what came out is shown at once.
    if ws.active_id() == Some("ana_results") {
        ws.cancel();
    }
    accepted(ws);
}

/// The displacements of all studies.
fn numbers(ws: &Workspace) -> Vec<f64> {
    let a = ws.cx.doc.analysis().unwrap();
    let of = |s: &crate::analysis::Study| {
        let own = s.solution.as_ref().and_then(|s| s.as_static());
        own.expect("a solution").max_displacement
    };
    a.studies.iter().map(of).collect()
}

/// The row of the values table that has `what` in its first cell.
fn row_of(ws: &Workspace, key: &str, what: &str) -> usize {
    let rows = ws.sheet(key).rows;
    let found = rows.iter().position(|r| r.cells[0].text.contains(what));
    found.unwrap_or_else(|| panic!("no {what} in {rows:?}"))
}

/// Keeps the study as a template that asks for the force down.
fn keep(ws: &mut Workspace) {
    assert!(ws.run("ana_template_save"));
    ws.set_field_text("f_ana_tpl_name", "Bar check");
    let line = row_of(ws, "f_ana_tpl_values", "Force.1 z");
    ws.set_field_text(&format!("f_ana_tpl_values[#{line}, #2]"), "yes");
    ws.set_field_text(&format!("f_ana_tpl_values[#{line}, #0]"), FORCE);
    ws.set_field_text(&format!("f_ana_tpl_values[#{line}, #3]"), "-500");
    ws.ok();
    accepted(ws);
}

#[test]
fn the_form_gives_the_number_of_the_study() {
    let mut ws = case();
    keep(&mut ws);
    // As it was: the same number to the last digit.
    assert!(ws.run("ana_template_insert"));
    assert_eq!(ws.sheet("f_ana_tpl_form").rows.len(), 1);
    ws.ok();
    accepted(&ws);
    // Twice the force: a linear bar moves twice as far.
    assert!(ws.run("ana_template_insert"));
    ws.set_field_text(&format!("f_ana_tpl_form[{FORCE}, #1]"), "-200");
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let all = numbers(&ws);
    assert_eq!(all.len(), 3);
    assert_eq!(all[0], all[1]);
    assert!((all[2] / all[0] - 2.0).abs() < 1e-9, "{all:?}");
}

#[test]
fn what_is_no_value_is_refused_and_the_form_stays() {
    let mut ws = case();
    keep(&mut ws);
    assert!(ws.run("ana_template_insert"));
    ws.set_field_text(&format!("f_ana_tpl_form[{FORCE}, #1]"), "much");
    assert_eq!(ws.error, Some("err_ana_template_value"));
    ws.set_field_text(&format!("f_ana_tpl_form[{FORCE}, #1]"), "-501");
    assert_eq!(ws.error, Some("err_ana_template_limit"), "beyond the least");
    assert_eq!(ws.active_id(), Some("ana_template_insert"));
    ws.cancel();
    assert_eq!(ws.cx.doc.analysis().unwrap().studies.len(), 1);
}

#[test]
fn one_model_twice_shows_no_difference_and_a_change_shows() {
    let mut ws = case();
    keep(&mut ws);
    for force in ["-100", "-150"] {
        assert!(ws.run("ana_template_insert"));
        ws.set_field_text(&format!("f_ana_tpl_form[{FORCE}, #1]"), force);
        ws.ok();
        accepted(&ws);
    }
    let choose = |ws: &mut Workspace, key: &'static str, row: usize| {
        let selected = Some(row);
        ws.set_field(key, FieldValue::List { rows: 3, selected });
    };
    assert!(ws.run("ana_compare_studies"));
    choose(&mut ws, "f_ana_cmp_first", 0);
    choose(&mut ws, "f_ana_cmp_second", 1);
    let shown = |ws: &Workspace, key: &str| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(shown(&ws, "f_ana_cmp_none"));
    assert!(!shown(&ws, "f_ana_cmp_results"), "one is not computed");
    choose(&mut ws, "f_ana_cmp_second", 2);
    let sheet = ws.sheet("f_ana_cmp_rows");
    assert_eq!(sheet.rows.len(), 1, "{:?}", sheet.rows);
    let cells = &sheet.rows[0].cells;
    assert!(cells[1].text.contains("100") && cells[2].text.contains("150"));
    ws.ok();
    accepted(&ws);
}

/// Written after a run beside the analysis, under a name of the program's;
/// never without being asked.
#[test]
fn a_report_is_written_by_itself_after_a_run() {
    let mut ws = case();
    ws.saved("/work/Bar.kanalysis".to_owned());
    while ws.take_file_request().is_some() {}
    assert!(ws.run("undo"), "without its solution again");
    compute(&mut ws);
    assert_eq!(ws.take_file_request(), None);
    assert!(ws.run("ana_report"));
    ws.set_field("f_ana_rep_by_itself", FieldValue::Bool(true));
    ws.set_field("f_ana_pictures", FieldValue::Bool(false));
    ws.ok();
    accepted(&ws);
    let Some(FileRequest::Export { bytes, .. }) = ws.take_file_request() else {
        panic!("the report itself");
    };
    let once = String::from_utf8(bytes).unwrap();
    push_down(&mut ws, 50.0);
    assert!(ws.run("ana_compute"));
    ws.set_field("f_ana_in_list", FieldValue::Bool(true));
    ws.ok();
    accepted(&ws);
    for _ in 0..3000 {
        ws.follow_runs();
        if !ws.runs_go() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let Some(FileRequest::WriteFiles { files }) = ws.take_file_request() else {
        panic!("a report by itself");
    };
    let [(place, page)] = &files[..] else {
        panic!("one file");
    };
    assert_eq!(place, "/work/Bar report.html");
    assert!(page.contains("Static.1") && *page != once);
    assert_eq!(ws.take_file_request(), None, "once for a run");
}
