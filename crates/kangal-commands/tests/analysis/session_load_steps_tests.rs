// SPDX-License-Identifier: AGPL-3.0-or-later
//! Load Steps (docs/design/nonlinear-case.md, "Steps") in the window, on a
//! steel bar of 120 by 20 by 10 held at one end: each step a value of its own,
//! and steps added later go on from where the last run stood.

use crate::analysis::{NonlinearValues, StudyKind, Way};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, choose_row, clamp, press, Made};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;

/// 100 MPa on the 200 mm² of the bar.
const PULL: f64 = 20_000.0;

fn times(ws: &mut Workspace, value: f64) {
    choose_row(ws, "f_ana_step_items", 0);
    ws.set_field("f_ana_step_changes", FieldValue::Bool(true));
    ws.set_field("f_ana_step_times", FieldValue::Number(value));
}

/// A nonlinear case of the pulled bar, which stays elastic.
fn case() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    press(&mut ws, PULL);
    assert!(begin_study(&mut ws, "ana_case_nonlinear"));
    choose(&mut ws, "f_ana_copy", "Static.1");
    ws.set_field("f_ana_yields", FieldValue::Bool(false));
    ws.ok();
    accepted(&mut ws);
    ws
}

/// Computes the current study: its numbers and its notes.
fn computed(ws: &mut Workspace) -> (NonlinearValues, Vec<String>) {
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let values = solution.as_nonlinear().unwrap().clone();
    (values, solution.notes.clone())
}

#[test]
fn steps_added_later_go_on_from_the_last_run() {
    let mut ws = case();
    assert!(ws.run("ana_load_steps"));
    // It opens on one step that loads the bar whole.
    assert_eq!(ws.list_rows("f_ana_load_steps").len(), 1);
    ws.press("f_ana_step_add");
    times(&mut ws, 0.5);
    ws.ok();
    accepted(&mut ws);
    let study = ws.current_study().unwrap();
    let kind = |ws: &Workspace| ws.cx.doc.analysis().unwrap().study(study).unwrap().kind;
    assert!(matches!(kind(&ws), StudyKind::Nonlinear(l) if l.way == Way::Steps));

    let (first, notes) = computed(&mut ws);
    let factors: Vec<f64> = first.states.iter().map(|s| s.factor).collect();
    assert_eq!(factors, [1.0, 2.0], "each state says its step");
    assert_eq!((first.steps.len(), &first.ended), (2, &None));
    let whole = first.states[0].path;
    assert!((first.states[1].path / whole - 0.5).abs() < 1e-3);
    assert!(!notes.iter().any(|n| n.contains("went on")), "{notes:?}");

    assert!(ws.run("ana_load_steps"));
    choose_row(&mut ws, "f_ana_load_steps", 1);
    ws.press("f_ana_step_add");
    times(&mut ws, 2.0);
    ws.ok();
    accepted(&mut ws);
    let (on, notes) = computed(&mut ws);
    assert!(notes.iter().any(|n| n.contains("went on")), "{notes:?}");
    assert_eq!(on.states.len(), 3);
    assert!((on.states[2].path / on.states[0].path - 2.0).abs() < 1e-3);
    assert_eq!(on.reached, 3.0);

    // A step before them that changes: all of it is computed again.
    assert!(ws.run("ana_load_steps"));
    choose_row(&mut ws, "f_ana_load_steps", 0);
    times(&mut ws, 1.5);
    ws.ok();
    accepted(&mut ws);
    let (anew, notes) = computed(&mut ws);
    assert!(!notes.iter().any(|n| n.contains("went on")), "{notes:?}");
    assert!((anew.states[0].path / whole - 1.5).abs() < 1e-3);
}

#[test]
fn a_table_without_steps_lets_the_loads_rise() {
    let mut ws = case();
    assert!(ws.run("ana_load_steps"));
    ws.ok();
    accepted(&mut ws);
    assert!(ws.run("ana_load_steps"));
    ws.press("f_ana_step_remove");
    ws.ok();
    accepted(&mut ws);
    let id = ws.current_study().unwrap();
    let study = ws.cx.doc.analysis().unwrap().study(id).unwrap();
    assert!(study.steps.is_empty());
    assert!(matches!(study.kind, StudyKind::Nonlinear(l) if l.way == Way::Up));
}

/// The second half of the bar comes in the second step with the load that
/// presses on it. Before that nothing is loaded and it is not drawn; then the
/// whole bar shortens as one.
#[test]
fn a_body_comes_in_a_later_step() {
    let mut ws = analysis_of(Made::TwoBodies);
    clamp(&mut ws);
    press(&mut ws, PULL);
    let young = {
        let a = ws.cx.doc.analysis().unwrap();
        let source = ws.cx.analysis.source.as_ref().unwrap();
        let bodies = crate::analysis_bodies::taking(a, source);
        let own =
            crate::analysis_bodies::material_of_body(a, &a.studies[0], source, bodies[0].entry);
        own.unwrap().young_modulus
    };
    let second = ws.cx.doc.analysis().unwrap().bodies[1].name.clone();
    assert!(begin_study(&mut ws, "ana_case_nonlinear"));
    choose(&mut ws, "f_ana_copy", "Static.1");
    ws.set_field("f_ana_yields", FieldValue::Bool(false));
    ws.ok();
    accepted(&mut ws);
    assert!(ws.run("ana_load_steps"));
    ws.press("f_ana_step_add");
    choose(&mut ws, "f_ana_step_items", &second);
    ws.set_field("f_ana_step_changes", FieldValue::Bool(true));
    let there = ws.dialog().unwrap();
    let there = there.iter().find(|f| f.key == "f_ana_step_there").unwrap();
    assert!(
        matches!(there.value, FieldValue::Bool(true)),
        "a body comes"
    );
    ws.ok();
    accepted(&mut ws);
    let (v, _) = computed(&mut ws);
    assert_eq!((v.states.len(), &v.ended), (2, &None));
    assert!(v.states[0].displacement.value < 1e-9);
    let want = 100.0 / young * crate::bars::LENGTH;
    assert!((v.states[1].path / want - 1.0).abs() < 0.01, "{want}");
    let id = ws.current_study().unwrap();
    let steps = &ws.cx.analysis.results[&id].1.steps;
    assert!(!steps[0].hidden.is_empty() && steps[1].hidden.is_empty());
}
