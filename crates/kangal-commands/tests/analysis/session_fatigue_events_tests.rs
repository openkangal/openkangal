// SPDX-License-Identifier: AGPL-3.0-or-later
//! Load events, faces that are judged and a rule for notches in a Fatigue
//! study (docs/design/study-kinds.md, "Fatigue"): a pulled bar of S355, whose
//! life at a range `s` is `2e6 (160 / s)^3`.

use crate::analysis::Repeats;
use crate::bars::{analysis_of, clamp, press, Made};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::fatigue_tests::{choice, compute, edit, material, values};
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;
use glam::DVec3;

/// The bar with a Fatigue study whose loads come as events, and its stress.
fn bar() -> (Workspace, f64) {
    let mut ws = analysis_of(Made::OneBody);
    material(&mut ws, "Steel S355");
    clamp(&mut ws);
    press(&mut ws, -40_000.0);
    let largest = solve(&mut ws).max_von_mises;
    assert!(ws.disabled_reason("ana_judged_faces").is_some());
    assert!(begin_study(&mut ws, "ana_case_fatigue"));
    ws.ok();
    accepted(&ws);
    (ws, largest)
}

fn come_as(ws: &mut Workspace, selected: usize) {
    edit(ws);
    choice(ws, "f_ana_load_comes", Repeats::KEYS, selected);
    ws.ok();
    accepted(ws);
}

fn event(ws: &mut Workspace, times: f64, rows: &str) {
    assert!(ws.run("ana_load_event"), "{:?}", ws.error);
    ws.set_field("f_ana_event_times", FieldValue::Number(times));
    ws.set_field_text("f_ana_event_rows", rows);
    assert_eq!(ws.error, None);
    ws.ok();
    accepted(ws);
}

fn remarks(ws: &Workspace) -> String {
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    solution.notes.join("\n")
}

fn by_hand(range: f64) -> f64 {
    2e6 * (160.0 / range).powi(3)
}

/// A pull that comes once and a push that comes twice in a repeat: at worst
/// one swing from one to the other and one push; each by itself, three
/// smaller ones.
#[test]
fn a_pull_and_a_push_meet_at_worst() {
    let (mut ws, largest) = bar();
    assert!(ws.disabled_reason("ana_load_event").is_some());
    come_as(&mut ws, Repeats::Events.index());
    event(&mut ws, 1.0, "0 0 0 0; 0.8 0 0 0");
    event(&mut ws, 2.0, "0 0 0 0; -0.6 0 0 0");
    compute(&mut ws);
    let met = 1.0 / by_hand(1.4 * largest) + 1.0 / by_hand(0.6 * largest);
    let life = values(&ws).life.unwrap();
    assert!((life * met - 1.0).abs() < 1e-3, "{life}");
    let said = remarks(&ws);
    let wanted = "the top of Load Event.1 after the bottom of Load Event.2";
    assert!(said.contains(wanted), "{said}");
    edit(&mut ws);
    let options: &'static [&'static str] = &[];
    let never = FieldValue::Choice {
        options,
        selected: 1,
    };
    ws.set_field("f_ana_events_meet", never);
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let apart = 1.0 / by_hand(0.8 * largest) + 2.0 / by_hand(0.6 * largest);
    let life = values(&ws).life.unwrap();
    assert!((life * apart - 1.0).abs() < 1e-3, "{life}");
}

/// Only the top of the bar is judged; the places left out are told.
#[test]
fn the_verdict_goes_by_the_judged_faces() {
    let (mut ws, _) = bar();
    compute(&mut ws);
    let whole = values(&ws);
    assert!(ws.run("ana_judged_faces"), "{:?}", ws.error);
    click_at(&mut ws, DVec3::new(60.0, 10.0, 10.0), DVec3::Z);
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let top = values(&ws);
    assert!((top.at[2] - 10.0).abs() < 1e-6, "{:?}", top.at);
    assert!(top.safety >= whole.safety * (1.0 - 1e-9));
    let said = remarks(&ws);
    assert!(said.contains("only the Judged Faces decide"), "{said}");
}

/// The even stress of the bar counts whole, and the remark says so.
#[test]
fn a_rule_for_notches_leaves_an_even_stress_alone() {
    let (mut ws, _) = bar();
    compute(&mut ws);
    let peak = values(&ws).safety;
    edit(&mut ws);
    let options: &'static [&'static str] = &[];
    let line = FieldValue::Choice {
        options,
        selected: 1,
    };
    ws.set_field("f_ana_notch", line);
    ws.set_field("f_ana_notch_length", FieldValue::Number(0.1));
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let counted = values(&ws).safety;
    assert!(counted >= peak * (1.0 - 1e-6), "{counted} for {peak}");
    let said = remarks(&ws);
    assert!(said.contains("0.1000 mm, as typed"), "{said}");
}
