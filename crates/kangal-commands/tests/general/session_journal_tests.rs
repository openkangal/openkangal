// SPDX-License-Identifier: AGPL-3.0-or-later
//! The command journal (docs/design/journal.md): recording through the
//! session's own entry points, the text form and replay.

use crate::command::FieldValue;
use crate::journal::{Journal, JournalError, Step};
use crate::naming::{FaceName, Role, SubName};
use crate::session::Session;
use crate::sketch::ElementId;
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn face(feature: crate::doc::FeatureId, role: Role, element: u32) -> FaceName {
    FaceName {
        feature,
        role,
        element: ElementId(element),
        piece: 0,
        instance: None,
        seen: None,
    }
}

/// A sketch with a typed rectangle and a circle, a Pad, a Chamfer of the top
/// front edge, then an undo and a redo.
fn drive(s: &mut Session) {
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(0.0, 0.0), 0.0);
    s.set_live("lf_width", Some(FieldValue::Length(40.1)));
    s.set_live("lf_height", Some(FieldValue::Length(20.0 / 3.0)));
    assert_eq!(s.active_id(), None);
    assert!(s.run("circle"));
    s.point(v(20.0, 4.0), 0.0);
    s.point(v(21.5, 4.0), 0.0);
    s.hover(v(1.0, 1.0), 0.5);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let pad = s.cx.doc.state.features.last().unwrap().id;
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    let mut faces = vec![face(pad, Role::EndCap, 1), face(pad, Role::Side, 1)];
    faces.sort();
    let name = SubName::Edge(faces.into());
    let shape = &s.cx.build.shapes[0];
    let (feature, sub) = (shape.feature, shape.resolve(&name).expect("the edge"));
    s.click_sub(feature, sub, false);
    s.set_field("f_chamfer_length1", FieldValue::Length(1.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.run("undo"));
    assert!(s.run("redo"));
}

fn state_text(s: &Session) -> String {
    serde_json::to_string(&s.cx.doc.state).unwrap()
}

#[test]
fn a_recorded_session_replays_to_the_same_document() {
    let mut a = Session::new();
    drive(&mut a);
    let journal = a.journal();
    // Hover, camera and the like are not steps; a refused or failed action is not either.
    assert!(!journal
        .steps
        .iter()
        .any(|s| matches!(s, Step::Run { command, .. } if command.starts_with("view_"))));
    assert!(journal.steps.len() > 15);

    // Through the text, as a file would go.
    let text = journal.text();
    let parsed = Journal::parse(&text).expect("the journal reads back");
    assert_eq!(parsed, journal);
    assert_eq!(parsed.text(), text);

    let mut b = Session::new();
    let result = b.replay(&parsed);
    assert_eq!(result.failure, None);
    assert_eq!(result.done, parsed.steps.len());
    assert_eq!(state_text(&a), state_text(&b));
    // The replay is part of the history of the session that ran it.
    assert_eq!(b.journal().steps.len(), a.journal().steps.len());
    assert_eq!(
        b.cx.doc.can_undo(),
        a.cx.doc.can_undo(),
        "each step keeps its own undo entry"
    );
    // The same solid: volume from the exact geometry.
    assert_eq!(
        a.cx.build.shapes[0].mesh.volume(),
        b.cx.build.shapes[0].mesh.volume()
    );
}

#[test]
fn a_replay_can_be_undone_step_by_step_like_the_original() {
    let mut a = Session::new();
    drive(&mut a);
    let mut b = Session::new();
    assert!(b.run_macro(&a.journal().text()).unwrap().is_ok());
    for _ in 0..3 {
        assert!(a.run("undo"));
        assert!(b.run("undo"));
        assert_eq!(state_text(&a), state_text(&b));
    }
}

#[test]
fn a_step_the_session_refuses_stops_the_replay_and_keeps_the_earlier_steps() {
    let mut a = Session::new();
    drive(&mut a);
    let mut journal = a.journal();
    // Break the click on the sketch plane's first element... by name: the
    // element does not exist.
    let at = journal
        .steps
        .iter()
        .position(|s| matches!(s, Step::Point { .. }))
        .unwrap();
    journal.steps.insert(
        at,
        Step::ClickElement {
            sketch: crate::doc::FeatureId(1),
            element: ElementId(99),
            additive: false,
        },
    );
    let mut b = Session::new();
    let result = b.replay(&journal);
    let failure = result.failure.clone().expect("stopped");
    assert_eq!(failure.step, at + 1);
    assert_eq!(failure.text, journal.steps[at].text());
    assert!(failure.reason.contains("99"), "{}", failure.reason);
    assert_eq!(result.done, at);
    // The steps before it were applied: the sketch exists and is being edited.
    assert!(b.cx.active_sketch.is_some());
    assert!(result.text(b.lang).contains(&format!("step {}", at + 1)));
    assert_eq!(b.macro_message().map(|m| m.1), Some(false));

    // An unknown command and a value that does not fit stop too.
    let mut c = Session::new();
    let bad = Journal::parse(
        "{\"openkangal_journal\":1}\n{\"step\":\"run\",\"command\":\"rectangle\"}\n",
    )
    .unwrap();
    let failure = c.replay(&bad).failure.unwrap();
    assert_eq!(failure.step, 1);
    assert!(!failure.reason.is_empty());
    let bad = Journal::parse(
        "{\"openkangal_journal\":1}\n{\"step\":\"run\",\"command\":\"sketch\"}\n{\"step\":\"set\",\"key\":\"nope\",\"value\":{\"type\":\"length\",\"v\":1.0}}\n",
    )
    .unwrap();
    assert_eq!(Session::new().replay(&bad).failure.unwrap().step, 2);
}

#[test]
fn garbage_a_newer_version_and_an_unknown_step_are_errors_and_change_nothing() {
    let mut s = Session::new();
    let before = state_text(&s);
    for text in [
        "",
        "not json at all",
        "{\"openkangal_journal\":9}\n",
        "{\"openkangal_journal\":1}\n{\"step\":\"teleport\"}\n",
        "{\"openkangal_journal\":1}\n[1,2,3]\n",
    ] {
        let err = s.run_macro(text).expect_err(text);
        assert!(!err.text(s.lang).is_empty());
        assert_eq!(state_text(&s), before);
    }
    assert_eq!(s.run_macro("x").unwrap_err(), JournalError::NotAJournal);
    // Absurd numbers in a hand-edited file are refused, not run.
    let huge = "{\"openkangal_journal\":1}\n{\"step\":\"run\",\"command\":\"sketch\"}\n{\"step\":\"click\",\"feature\":1}\n{\"step\":\"run\",\"command\":\"line\"}\n{\"step\":\"point\",\"x\":1e300,\"y\":0,\"tol\":0}\n";
    let result = s.run_macro(huge).unwrap();
    assert_eq!(result.failure.unwrap().step, 4);
}

#[test]
fn a_new_document_starts_a_new_journal_and_opening_is_a_note_not_a_step() {
    let mut s = Session::new();
    drive(&mut s);
    assert!(s.journal().steps.len() > 5);
    let text = s.document_text();
    assert!(s.opened(&text, Some("part.kpart".into())));
    let journal = s.journal();
    assert_eq!(journal.steps.len(), 1);
    assert!(matches!(&journal.steps[0], Step::Note { text } if text.contains("part")));
    // A note replays as nothing.
    let mut other = Session::new();
    assert!(other.replay(&journal).is_ok());
    assert_eq!(
        other.cx.doc.state.features.len(),
        s.cx.doc.state.features.len() - 3
    );
}

#[test]
fn the_journal_commands_ask_the_front_end_for_files() {
    use crate::command::FileRequest;
    let mut s = Session::new();
    drive(&mut s);
    let steps = s.journal().steps.len();
    assert!(s.run("journal_save"));
    match s.cx.file_request.take() {
        Some(FileRequest::Export {
            extension, bytes, ..
        }) => {
            assert_eq!(extension, "kjournal");
            let text = String::from_utf8(bytes).unwrap();
            assert_eq!(Journal::parse(&text).unwrap().steps.len(), steps);
        }
        other => panic!("{other:?}"),
    }
    assert!(s.run("journal_run"));
    assert_eq!(s.cx.file_request.take(), Some(FileRequest::Macro));
    // Neither is a step of the journal.
    assert_eq!(s.journal().steps.len(), steps);
}

#[test]
fn a_failed_ok_and_a_refused_command_leave_no_step() {
    let mut s = Session::new();
    let before = s.journal().steps.len();
    assert!(!s.run("rectangle"));
    assert!(!s.run("no_such_command"));
    assert!(s.run("pad"));
    // OK without a profile fails and says so: not a step.
    s.ok();
    assert!(s.error.is_some());
    assert_eq!(s.journal().steps.len(), before + 1, "only run pad");
    s.cancel();
    s.cancel();
    assert_eq!(
        s.journal().steps.len(),
        before + 2,
        "one cancel; the second had nothing to end"
    );
}

/// A pad on a sketch of the plane named "xy plane" / the first plane.
fn padded(s: &mut Session, plane: crate::doc::FeatureId) {
    assert!(s.run("sketch"));
    s.click(plane, false);
    assert!(s.run("rectangle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(20.0, 10.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, None);
}

#[test]
fn a_journal_finds_its_objects_by_name_in_another_document() {
    // Taken down in a part that has features already.
    let mut a = Session::new();
    let xy = a.cx.doc.state.features[0].id;
    padded(&mut a, xy);
    let text = a.document_text();
    assert!(a.opened(&text, None));
    let features = a.cx.doc.state.features.iter();
    let sketch = features.rev().find(|f| f.name.starts_with("Sketch"));
    let (sketch, name) = sketch.map(|f| (f.id, f.name.clone())).unwrap();
    a.click(sketch, false);
    assert!(a.run("hide_show"));
    padded(&mut a, xy);
    let journal = a.journal();
    let start = journal.start.as_ref().expect("it says on what");
    assert_eq!(start.objects[&sketch.0], name);
    let kept = journal.text();
    // Another document whose ids differ: one pad more before.
    let mut b = Session::new();
    let plane = b.cx.doc.state.features[0].id;
    padded(&mut b, plane);
    padded(&mut b, plane);
    let before = b.cx.doc.state.features.len();
    let r = b.run_macro(&kept).unwrap();
    assert!(r.is_ok(), "{r:?}");
    assert!(b.cx.doc.state.features.len() > before);
    let named = |f: &&crate::doc::Feature| f.name == name;
    assert_eq!(b.cx.doc.state.features.iter().filter(named).count(), 1);
    // One without that object: the step says its name, nothing is guessed.
    let mut c = Session::new();
    let r = c.run_macro(&kept).unwrap();
    let why = r.failure.expect("no such sketch");
    assert!(why.reason.contains(&name), "{}", why.reason);
}

#[test]
fn a_macro_runs_with_the_settings_it_was_recorded_with() {
    let mut a = Session::new();
    a.cx.grid.snap = false;
    let xy = a.cx.doc.state.features[0].id;
    padded(&mut a, xy);
    a.cx.grid.dimensional = false;
    assert!(a.run("sketch"));
    let journal = a.journal();
    assert!(!journal.start.as_ref().unwrap().settings.snap);
    let told = |s: &&Step| matches!(s, Step::Settings { .. });
    assert_eq!(journal.steps.iter().filter(told).count(), 1);
    let mut b = Session::new();
    let own = (b.cx.grid.snap, b.cx.grid.dimensional);
    assert!(b.replay(&journal).is_ok());
    assert_eq!((b.cx.grid.snap, b.cx.grid.dimensional), own);
}
