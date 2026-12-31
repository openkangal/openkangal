// SPDX-License-Identifier: AGPL-3.0-or-later
//! The run list by tool calls, with real processes (docs/design/run-list.md):
//! an agent puts studies into it, goes on, and asks how far they are.

use super::analysis::{bar, click_face, ok, run, set};
use super::*;
use kangal_core::analysis::Values;
use kangal_simjob::Program;

const STUDIES: usize = 6;
/// This one may slide away, so its computation fails.
const LOOSE: usize = 3;

/// A bar with so many static cases, each with a force of its own.
fn cases() -> Agent {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    bar(&mut a);
    a.call("new_document", json!({"kind": "analysis"}));
    ok(&mut a);
    let solid = a.state()["solids"][0]["feature"]
        .as_str()
        .unwrap()
        .to_owned();
    for n in 1..=STUDIES {
        let add = json!({"edit": "add", "kind": "ana_case_static"});
        a.call("study_map_edit", add);
        let all = json!({"edit": "connect", "source": "all", "to": format!("Static.{n}")});
        a.call("study_map_edit", all);
        if n == 1 {
            run(&mut a, "ana_mesh");
            set(&mut a, "f_ana_size", json!(8));
            ok(&mut a);
        }
        let hold = if n == LOOSE {
            "ana_slider"
        } else {
            "ana_clamp"
        };
        run(&mut a, hold);
        click_face(&mut a, &solid, [-1.0, 0.0, 0.0]);
        ok(&mut a);
        run(&mut a, "ana_force");
        click_face(&mut a, &solid, [1.0, 0.0, 0.0]);
        set(&mut a, "f_ana_force_z", json!(-10 * n as i64));
        ok(&mut a);
        a.call("click_empty", json!({}));
    }
    a
}

fn values(a: &Agent) -> Vec<Option<Values>> {
    let analysis = a.server.workspace.cx.doc.analysis().unwrap();
    let of = |s: &kangal_core::analysis::Study| Some(s.solution.as_ref()?.values.clone());
    analysis.studies.iter().map(of).collect()
}

/// Asks until nothing of the list is left to do; the rows then.
fn wait(a: &mut Agent) -> Vec<Value> {
    for _ in 0..1200 {
        let work = a.call("running_work", json!({}));
        if work["runs_go"] == false {
            return work["runs"].as_array().unwrap().clone();
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("the list does not end");
}

#[test]
fn two_at_once_give_the_same_as_one_by_one() {
    let program = Program::at(env!("CARGO_BIN_EXE_openkangal-mcp"));
    kangal_commands::analysis_apart::compute_with(program);
    let mut one_by_one = cases();
    run(&mut one_by_one, "ana_compute");
    ok(&mut one_by_one);

    let mut a = cases();
    run(&mut a, "ana_compute");
    set(&mut a, "f_ana_in_list", json!(true));
    ok(&mut a);
    let runs = wait(&mut a);
    assert_eq!(runs.len(), STUDIES);
    for (i, row) in runs.iter().enumerate() {
        let want = if i + 1 == LOOSE { "failed" } else { "done" };
        assert_eq!(row["state"], want, "{row}");
    }
    // A slider on a face square to X leaves two shifts and the turn about X.
    let why = runs[LOOSE - 1]["text"].as_str().unwrap();
    assert!(why.contains("moving along Y, Z; about X"), "{why}");
    let (here, there) = (values(&one_by_one), values(&a));
    assert_eq!(here.iter().flatten().count(), STUDIES - 1);
    assert_eq!(here, there);
}

/// One that is stopped gives nothing; the others are computed, and it can be
/// computed after all.
#[test]
fn one_is_stopped_and_the_others_go_on() {
    let program = Program::at(env!("CARGO_BIN_EXE_openkangal-mcp"));
    kangal_commands::analysis_apart::compute_with(program);
    let mut a = cases();
    run(&mut a, "ana_run_list");
    a.call("set_field", json!({"key": "f_run_list_add", "value": true}));
    set(&mut a, "f_run_list", json!(0));
    a.call(
        "set_field",
        json!({"key": "f_run_list_stop", "value": true}),
    );
    ok(&mut a);
    let runs = wait(&mut a);
    assert_eq!(runs[0]["state"], "stopped");
    assert_eq!(values(&a).iter().flatten().count(), STUDIES - 2);
    run(&mut a, "ana_run_list");
    set(&mut a, "f_run_list", json!(0));
    a.call(
        "set_field",
        json!({"key": "f_run_list_again", "value": true}),
    );
    assert_eq!(wait(&mut a)[0]["state"], "done");
}

/// Asks until row `at` has a process that computes; its number.
fn process_of(a: &mut Agent, at: usize) -> u64 {
    for _ in 0..1200 {
        let work = a.call("running_work", json!({}));
        if let Some(id) = work["runs"][at]["process"].as_u64() {
            return id;
        }
        assert_eq!(work["runs_go"], true, "{work}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("no process begins");
}

/// Ends the process `id` as somebody at the task manager would.
fn end_process(id: u64) {
    let id = id.to_string();
    let (program, arguments) = match cfg!(windows) {
        true => ("taskkill", vec!["/F", "/PID", id.as_str()]),
        false => ("kill", vec![id.as_str()]),
    };
    let mut command = std::process::Command::new(program);
    let ended = command.args(arguments).output().expect("it is there");
    assert!(ended.status.success(), "{ended:?}");
}

/// A process that is ended from outside costs its own study, told in words;
/// the document and the other studies are as if nothing had been.
#[test]
fn a_process_ended_from_outside_costs_one_study() {
    let program = Program::at(env!("CARGO_BIN_EXE_openkangal-mcp"));
    kangal_commands::analysis_apart::compute_with(program);
    let mut a = cases();
    // Elements so small that the first one takes a while.
    run(&mut a, "ana_mesh");
    set(&mut a, "f_ana_size", json!(1.5));
    ok(&mut a);
    let part = a.state()["solids"].clone();
    run(&mut a, "ana_compute");
    set(&mut a, "f_ana_in_list", json!(true));
    ok(&mut a);
    end_process(process_of(&mut a, 0));
    // The others are not needed as fine as that.
    run(&mut a, "ana_mesh");
    set(&mut a, "f_ana_size", json!(8));
    ok(&mut a);
    let runs = wait(&mut a);
    assert_eq!(runs[0]["state"], "failed", "{}", runs[0]);
    assert!(runs[0]["text"].as_str().unwrap().len() > 20, "{}", runs[0]);
    assert_eq!(runs[5]["state"], "done", "{}", runs[5]);
    assert_eq!(a.state()["solids"], part);
    let analysis = a.server.workspace.cx.doc.analysis().unwrap();
    assert_eq!(analysis.studies.len(), STUDIES);
    assert_eq!(values(&a)[0], None);
}
