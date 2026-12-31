// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies computed beside the work (docs/design/run-list.md), here on a
//! thread: a test program is none that can be started as a worker.

use crate::analysis_state::{status, Status};
use crate::bars::{analysis_of, clamp, press, push_down, Made};
use crate::command::FieldValue;
use crate::runs::State;
use crate::workspace::Workspace;
use std::time::Duration;

/// A clamped bar pushed down, elements of 8 mm.
fn case() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    ws
}

fn into_the_list(ws: &mut Workspace) {
    assert!(ws.run("ana_compute"));
    ws.set_field("f_ana_in_list", FieldValue::Bool(true));
    ws.ok();
    assert_eq!((ws.error, ws.active_id()), (None, None));
    assert!(ws.runs_go());
}

/// Carries the list on until `done`.
fn follow(ws: &mut Workspace, done: impl Fn(&Workspace) -> bool) {
    for _ in 0..3000 {
        ws.follow_runs();
        if done(ws) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the list does not go on");
}

fn state(ws: &Workspace) -> State {
    ws.cx.runs.list().runs[0].state.clone()
}

#[test]
fn a_list_gives_what_compute_gives() {
    let mut ws = case();
    into_the_list(&mut ws);
    follow(&mut ws, |ws| !ws.runs_go());
    assert_eq!(state(&ws), State::Done);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let study = |ws: &Workspace| ws.cx.doc.analysis().unwrap().studies[0].clone();
    let beside = study(&ws).solution.unwrap();
    let id = study(&ws).id;
    let fields = ws.cx.analysis.results[&id].1.clone();
    // One undo step takes it back, and Compute gives the same.
    assert!(ws.run("undo"));
    assert_eq!(study(&ws).solution, None);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(study(&ws).solution, Some(beside));
    assert!(ws.cx.analysis.results[&id].1 == fields);
}

/// A window of the analysis holds a copy: what comes meanwhile waits for it.
#[test]
fn an_open_window_overwrites_no_result() {
    let mut ws = case();
    into_the_list(&mut ws);
    ws.follow_runs();
    assert!(ws.run("ana_mesh"));
    let over = |ws: &Workspace| {
        let text = ws.cx.runs.list().runs[0].text(ws.lang);
        text.contains("open window")
    };
    follow(&mut ws, over);
    assert_eq!(state(&ws), State::Running);
    ws.cancel();
    follow(&mut ws, |ws| !ws.runs_go());
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
}

/// What changes while it waits counts, what changes while it runs puts the
/// result out of date.
#[test]
fn it_is_computed_as_it_stands_when_its_turn_comes() {
    let mut ws = case();
    into_the_list(&mut ws);
    press(&mut ws, 50.0);
    follow(&mut ws, |ws| !ws.runs_go());
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));

    press(&mut ws, 60.0);
    into_the_list(&mut ws);
    ws.follow_runs();
    assert_eq!(state(&ws), State::Running);
    press(&mut ws, 70.0);
    follow(&mut ws, |ws| !ws.runs_go());
    let a = ws.cx.doc.analysis().unwrap();
    let now = status(a, &a.studies[0], &ws.cx.analysis);
    assert_eq!(now, Status::OutOfDate { computed: true });
}

/// The window: rows, settings, hold back and let go, close when done.
#[test]
fn the_window_steers_the_list() {
    let mut ws = case();
    assert!(ws.run("ana_run_list"));
    ws.set_field("f_run_list_held", FieldValue::Bool(true));
    ws.press("f_run_list_add");
    ws.follow_runs();
    assert_eq!(state(&ws), State::Waiting);
    let chosen = FieldValue::Table {
        rows: 1,
        selected: Some(0),
    };
    ws.set_field("f_run_list", chosen);
    ws.press("f_run_list_hold");
    ws.set_field("f_run_list_held", FieldValue::Bool(false));
    ws.follow_runs();
    assert!(!ws.runs_go(), "it is held back");
    ws.set_field("f_run_list_closes", FieldValue::Bool(true));
    ws.press("f_run_list_let_go");
    assert_eq!(ws.sheet("f_run_list").rows.len(), 1);
    follow(&mut ws, |ws| !ws.runs_go());
    assert_eq!(state(&ws), State::Done);
    assert_eq!(ws.active_id(), None, "the window closed");
    // Nothing is left to add.
    assert!(ws.run("ana_run_list"));
    ws.press("f_run_list_add");
    assert_eq!(ws.error, Some("err_run_list_none"));
}
