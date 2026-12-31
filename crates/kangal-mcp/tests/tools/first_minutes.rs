// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first ten minutes of a new person over the agent interface: what goes
//! wrong there is said in words that help, and nothing is ignored silently.

use super::analysis::{bar, static_case};
use super::*;
use kangal_mcp::storage::{FileSystem, Storage};

fn notes(r: &Value) -> String {
    r["notes"].to_string()
}

#[test]
fn a_click_the_command_does_not_take_is_told() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "hole"}));
    let r = a.call("click_feature", json!({"feature": "Pad.1"}));
    let said = notes(&r);
    assert!(
        said.contains("'hole' does not take 'Pad.1'") && said.contains("plane or face"),
        "{r}"
    );
    // One that it takes is no matter for a note.
    let face = json!({"kind": "face", "near": [20, 10, 20], "limit": 1});
    let found = a.call("find_subs", face);
    let name = &found["matches"][0]["name"];
    let click = json!({"feature": "PartBody", "name": name, "at": [20, 10, 20]});
    let r = a.call("click_sub", click);
    assert!(r["notes"].is_null(), "{r}");
}

#[test]
fn a_pocket_beside_the_part_is_told_at_every_step() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "circle"}));
    a.call("sketch_point", json!({"x": 80, "y": 10, "snap": "off"}));
    a.call("sketch_point", json!({"x": 84, "y": 10, "snap": "off"}));
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "pocket"}));
    let r = a.call("set_field", json!({"key": "f_reversed", "value": true}));
    let said = "Changes nothing: there is no material where it cuts";
    assert_eq!(r["dialog"]["note"], said, "{r}");
    assert_eq!(r["dialog"]["can_ok"], true);
    let r = a.call("ok", json!({}));
    assert_eq!(r["status_text"], format!("Pocket.1: {said}"), "{r}");
    let state = a.state();
    assert_eq!(state["warned_features"][0]["feature"], "Pocket.1");
    assert_eq!(state["warned_features"][0]["reason"], said);
    assert_eq!(state["failed_features"], json!([]));
}

/// A bar and an analysis of it, just made; the answer of its dialog's OK.
fn analysis_of_a_bar() -> (Agent, Value) {
    let mut a = Agent::with(Server::with_storage(Box::new(SharedStorage::default())));
    bar(&mut a);
    a.call("new_document", json!({"kind": "analysis"}));
    let r = a.call("ok", json!({}));
    (a, r)
}

#[test]
fn an_incomplete_study_names_what_is_missing() {
    let (mut a, made) = analysis_of_a_bar();
    assert!(!made.to_string().contains("removed feature"), "{made}");
    static_case(&mut a);
    a.call("run_command", json!({"command": "ana_compute"}));
    let listed = dialog_field(&a.state(), "f_ana_notes")["rows"].clone();
    let first = listed[0].as_str().unwrap();
    let r = a.try_call("ok", json!({}));
    let failed = r.value["failed"].as_str().unwrap_or_default();
    assert!(r.is_error && failed.contains("not complete"), "{failed}");
    assert!(failed.contains(first), "{failed}\n{listed}");
}

#[test]
fn what_is_added_to_a_study_is_among_the_changes() {
    let (mut a, _) = analysis_of_a_bar();
    let add = json!({"edit": "add", "kind": "ana_case_static"});
    let changes = a.call("study_map_edit", add)["changes"].to_string();
    assert!(changes.contains("added item Static.1"), "{changes}");
}

#[test]
fn documents_get_the_ending_of_their_kind() {
    let files = SharedStorage::default();
    let mut a = Agent::with(Server::with_storage(Box::new(files.clone())));
    padded_rectangle(&mut a);
    let r = a.call("save_file", json!({"path": "out.d/plate"}));
    assert!(notes(&r).contains("saved out.d/plate.kpart"), "{r}");
    a.call("save_file", json!({"path": "plate.kpart"}));
    let kept: Vec<String> = files.0.borrow().keys().cloned().collect();
    assert_eq!(kept, ["out.d/plate.kpart", "plate.kpart"]);
}

#[test]
fn a_file_that_cannot_be_reached_is_told_in_our_words() {
    let mut disk = FileSystem::default();
    let lost = "no such folder of ours/plate.step";
    let why = disk.write_bytes(lost, b"x").unwrap_err();
    assert!(why.contains("this folder does not exist"), "{why}");
    let why = disk.read("no such file of ours.kpart").unwrap_err();
    assert!(why.ends_with("there is no such file"), "{why}");
}

#[test]
fn an_export_that_does_not_go_says_what_does() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let r = a.try_call("export_file", json!({"path": "plate.dxf"}));
    assert!(
        r.is_error && r.text.contains("make a drawing of it"),
        "{}",
        r.text
    );
}

#[test]
fn a_command_that_is_not_here_is_told_with_the_one_meant() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let r = a.try_call("run_command", json!({"command": "fillet"}));
    assert!(r.is_error && r.text.contains("edge_fillet"), "{}", r.text);
    // Chamfer of the Sketcher, asked for on a solid.
    let r = a.try_call("run_command", json!({"command": "chamfer"}));
    assert!(
        r.is_error && r.text.contains("where Chamfer is '"),
        "{}",
        r.text
    );
}

#[test]
fn a_material_that_was_applied_is_among_the_changes() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("run_command", json!({"command": "apply_material"}));
    a.call("set_field", json!({"key": "f_mat_list", "value": "Steel"}));
    let changes = a.call("ok", json!({}))["changes"].to_string();
    assert!(
        changes.contains("material of") && changes.contains("Steel"),
        "{changes}"
    );
}

/// The solid that asked for its new version is the one that gets it.
#[test]
fn a_new_version_goes_into_the_solid_that_asked_for_it() {
    let files = SharedStorage::default();
    let mut a = Agent::with(Server::with_storage(Box::new(files.clone())));
    padded_rectangle(&mut a);
    a.call("export_file", json!({"path": "block.stp"}));
    a.call("new_document", json!({"kind": "part"}));
    a.call("import_file", json!({"path": "block.stp"}));
    a.call("click_feature", json!({"feature": "Solid.1"}));
    let r = a.call("run_command", json!({"command": "replace_solid"}));
    assert!(notes(&r).contains("import_file"), "{r}");
    a.call("import_file", json!({"path": "block.stp"}));
    let state = a.state().to_string();
    assert!(state.contains("Solid.1"), "{state}");
    assert!(!state.contains("Solid.2"), "{state}");
    // Once: the next file is a solid of its own again.
    a.call("import_file", json!({"path": "block.stp"}));
    assert!(a.state().to_string().contains("Solid.2"));
}
