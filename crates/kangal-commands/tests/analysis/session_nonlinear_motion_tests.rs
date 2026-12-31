// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nonlinear Motion in the window (docs/design/nonlinear-motion-case.md): a
//! steel cantilever of 120 by 20 by 10 under a load that comes at once.

use crate::analysis::{FormValues, Values, Weight};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, push_down, Made, LENGTH};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::results_tests::set_choice;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;

const FORCE: f64 = 100.0;

/// A study of the bar over 1.1 ms, which is more than half of its slowest
/// swing.
fn study(ws: &mut Workspace) {
    assert!(begin_study(ws, "ana_case_nonlinear_motion"));
    set_number(ws, "f_ana_motion_length", 0.0011);
}

fn set_number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

fn run(ws: &mut Workspace) -> String {
    let id = ws.current_study().unwrap();
    ws.compute_studies(Some(id));
    ws.ok();
    ws.analysis_status()
        .map(|s| s.text(ws.lang))
        .unwrap_or_default()
}

fn solved(ws: &mut Workspace) -> FormValues {
    let said = run(ws);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate), "{said}");
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    match &a.study(id).unwrap().solution.as_ref().unwrap().values {
        Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

/// By beam theory with steel.
fn sag() -> f64 {
    FORCE * LENGTH.powi(3) / (3.0 * 210_000.0 * 20.0 * 1000.0 / 12.0)
}

#[test]
fn a_load_that_comes_at_once_bends_twice_as_far() {
    let mut ws = analysis_of(Made::OneBody);
    study(&mut ws);
    set_choice(&mut ws, "f_ana_motion_record", "ana_motion_point");
    ws.set_field("f_ana_motion_at_x", FieldValue::Length(LENGTH));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    push_down(&mut ws, FORCE);
    let v = solved(&mut ws);
    let most = v.numbers["max_displacement"][0] / sag();
    assert!((1.85..2.1).contains(&most), "{most}");
    assert!(v.numbers["energy_off"][0] < 1.0);
    assert!(
        v.said.iter().all(|s| s.weight == Weight::Good),
        "{:?}",
        v.said
    );
    // The point is followed at every step, the pictures at some.
    let steps = v.numbers["steps"][0] as usize;
    assert_eq!(v.charts["way"][2].1.len(), steps + 1);
    let rows = v.tables["moments"].len();
    assert!(ws.run("ana_results"));
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(&mut ws, "f_ana_cases", "Nonlinear Motion.1");
    }
    assert!(ws.preview.is_some());
    assert_eq!(ws.list_rows("f_ana_motion_moments").len(), rows);
    ws.cancel();
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert_eq!(back.analysis(), ws.cx.doc.analysis());
}

/// A load that comes slowly by the table bends the bar as at rest.
#[test]
fn a_slow_table_bends_it_as_at_rest() {
    let mut ws = analysis_of(Made::OneBody);
    study(&mut ws);
    set_number(&mut ws, "f_ana_motion_length", 0.02);
    set_choice(&mut ws, "f_ana_motion_loads", "ana_motion_loads_table");
    ws.set_field_text("f_ana_course_motion_loads", "0 0; 0.018 1; 0.02 1");
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    push_down(&mut ws, FORCE);
    let v = solved(&mut ws);
    let most = v.numbers["max_displacement"][0] / sag();
    assert!((0.95..1.1).contains(&most), "{most}");
}

#[test]
fn a_motion_without_a_cause_is_refused() {
    let mut ws = analysis_of(Made::OneBody);
    study(&mut ws);
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    let said = run(&mut ws);
    assert!(said.contains("sets the bodies in motion"), "{said}");
}
