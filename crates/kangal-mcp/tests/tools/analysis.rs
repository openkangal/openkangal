// SPDX-License-Identifier: AGPL-3.0-or-later
//! An agent analyses a product of two glued bars by tool calls alone
//! (docs/design/analysis-bodies.md): the faces are found with list_subs, the
//! commands run with run_command, set_field and ok.

use super::*;

/// The index of the flat face of `solid` with this normal.
fn face_along(a: &mut Agent, solid: &str, normal: [f64; 3]) -> i64 {
    let subs = a.call("list_subs", json!({"feature": solid}));
    let along = |f: &Value| {
        let n = &f["surface"]["normal"];
        (0..3).all(|i| (n[i].as_f64().unwrap_or(9.0) - normal[i]).abs() < 1e-9)
    };
    let faces = subs["faces"].as_array().unwrap();
    let face = faces.iter().find(|f| along(f)).expect("a flat face");
    face["index"].as_i64().unwrap()
}

/// Clicks the flat face of `solid` with this normal.
pub(super) fn click_face(a: &mut Agent, solid: &str, normal: [f64; 3]) {
    let index = face_along(a, solid, normal);
    let face = json!({"feature": solid, "kind": "face", "index": index});
    a.call("click_sub", face);
}

pub(super) fn run(a: &mut Agent, command: &str) {
    a.call("run_command", json!({"command": command}));
}

pub(super) fn set(a: &mut Agent, key: &str, value: Value) {
    a.call("set_field", json!({"key": key, "value": value}));
}

pub(super) fn ok(a: &mut Agent) {
    a.call("ok", json!({}));
}

/// A static case on all there is to compute on.
pub(super) fn static_case(a: &mut Agent) {
    let add = json!({"edit": "add", "kind": "ana_case_static"});
    let said = a.call("study_map_edit", add).to_string();
    assert!(
        said.contains("open inputs: geometry, material, mesh"),
        "{said}"
    );
    let all = json!({"edit": "connect", "source": "all", "to": "Static.1"});
    a.call("study_map_edit", all);
}

/// The texts of the analysis tree.
fn tree(a: &mut Agent) -> Vec<String> {
    let state = a.state();
    let rows = state["analysis"]["tree"].as_array().expect("a tree");
    let text = |r: &Value| r["text"].as_str().unwrap().to_owned();
    rows.iter().map(text).collect()
}

/// A steel bar of 60 by 20 by 10, saved.
pub(super) fn bar(a: &mut Agent) {
    run(a, "sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    run(a, "rectangle");
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("sketch_point", json!({"x": 60, "y": 20}));
    run(a, "exit_sketch");
    run(a, "pad");
    set(a, "f_length", json!(10));
    ok(a);
    a.call("click_empty", json!({}));
    run(a, "apply_material");
    let list = dialog_field(&a.state(), "f_mat_list");
    let mut rows = list["rows"].as_array().unwrap().iter();
    let steel = rows.position(|r| r == "Steel").expect("Steel is listed");
    set(a, "f_mat_list", json!(steel));
    ok(a);
    a.call("save_file", json!({"path": "asm/Bar.kpart"}));
}

#[test]
fn an_agent_analyses_two_glued_bars() {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    bar(&mut a);
    a.call("new_document", json!({"kind": "product"}));
    for x in [0, 60] {
        let bars = json!({"paths": ["asm/Bar.kpart"], "at": [x, 0, 0]});
        a.call("insert_components", bars);
    }
    a.call("new_document", json!({"kind": "analysis"}));
    ok(&mut a);
    static_case(&mut a);
    let rows = tree(&mut a);
    let joined = |r: &String| r.ends_with(" : Bonded");
    assert_eq!(rows.iter().filter(|r| joined(r)).count(), 1, "{rows:?}");
    let state = a.state();
    let solids = state["solids"].as_array().unwrap().iter();
    let names: Vec<String> = solids
        .map(|s| s["feature"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names.len(), 2);

    run(&mut a, "ana_mesh");
    set(&mut a, "f_ana_size", json!(8));
    ok(&mut a);
    run(&mut a, "ana_clamp");
    click_face(&mut a, &names[0], [-1.0, 0.0, 0.0]);
    ok(&mut a);
    run(&mut a, "ana_force");
    click_face(&mut a, &names[1], [1.0, 0.0, 0.0]);
    set(&mut a, "f_ana_force_z", json!(-100));
    ok(&mut a);

    // The connection, by its name in the tree: a bonded one that is looked
    // at stays as it is.
    let rows = tree(&mut a);
    let row = rows.iter().find(|r| joined(r)).unwrap();
    let name = row.split(" : ").next().unwrap();
    a.call("click_feature", json!({"feature": name}));
    run(&mut a, "ana_edit");
    assert_eq!(a.state()["active_command"]["id"], "ana_connection");
    // The heading of the rows below it is no error: they are set by their keys.
    set(&mut a, "f_more", json!(true));
    ok(&mut a);
    // In one call, as by a double-click, also while another row is chosen;
    // a solid has no dialog, and the call says so.
    for (row, command) in [("Clamp.1", "ana_clamp"), (name, "ana_connection")] {
        a.call("activate", json!({"feature": row}));
        assert_eq!(a.state()["active_command"]["id"], command, "{row}");
        a.call("cancel", json!({}));
    }
    let r = a.try_call("activate", json!({"feature": names[0]}));
    assert!(r.is_error && r.value["failed"].is_string(), "{}", r.text);
    a.call("click_empty", json!({}));

    run(&mut a, "ana_compute");
    ok(&mut a);
    let state = a.state();
    assert_eq!(state["active_command"]["id"], "ana_results");
    let shown = dialog_field(&state, "f_ana_max_displacement");
    let text = shown["value"].as_str().unwrap_or_default().to_owned();
    let number = text.split_whitespace().next().unwrap_or_default();
    let moved: f64 = number.parse().unwrap_or_else(|_| panic!("{shown}"));
    // Beam theory without shear, which adds 0.5 %: F l3 / 3 E I.
    let want = 100.0 * 120.0_f64.powi(3) / (3.0 * 210_000.0 * 20.0 * 1000.0 / 12.0);
    assert!((moved / want - 1.0).abs() < 0.03, "{moved} for {want}");
}

/// A list of names is all a box holds afterwards, also when a support is edited;
/// with `additive` they come to what is there.
#[test]
fn names_take_the_place_of_the_faces_of_a_support() {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    bar(&mut a);
    a.call("new_document", json!({"kind": "analysis"}));
    ok(&mut a);
    static_case(&mut a);
    let solid = a.state()["solids"][0]["feature"].clone();
    let solid = solid.as_str().unwrap().to_owned();
    let [left, right] = [-1.0, 1.0].map(|x| {
        let index = face_along(&mut a, &solid, [x, 0.0, 0.0]) as usize;
        let subs = a.call("list_subs", json!({ "feature": solid }));
        let faces = subs["faces"].as_array().unwrap();
        faces[index]["name"].as_str().unwrap().to_owned()
    });
    run(&mut a, "ana_clamp");
    set(&mut a, "f_ana_faces", json!([left]));
    ok(&mut a);
    let held = |a: &mut Agent| dialog_field(&a.state(), "f_ana_faces")["filled"].clone();
    a.call("activate", json!({"feature": "Clamp.1"}));
    let before = held(&mut a);
    set(&mut a, "f_ana_faces", json!([right]));
    let one = held(&mut a);
    assert!(one.is_string() && one != before, "{one} after {before}");
    a.call(
        "set_field",
        json!({"key": "f_ana_faces", "value": [left], "additive": true}),
    );
    let two = held(&mut a);
    assert!(two != one && two != before, "{two}");
    // Both again by a list: neither more nor less.
    set(&mut a, "f_ana_faces", json!([right]));
    assert_eq!(held(&mut a), one);
    ok(&mut a);
}

/// The study map by tool calls: a heat case, a static case that goes on from
/// it, the wire between them, and a refusal in words.
#[test]
fn an_agent_steers_the_study_map() {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    bar(&mut a);
    a.call("new_document", json!({"kind": "analysis"}));
    ok(&mut a);
    let map = a.call("study_map", json!({"kinds": true}));
    assert!(map["studies"].as_array().unwrap().is_empty());
    let sources = map["sources"].as_array().unwrap();
    assert!(sources.iter().any(|s| s["source"] == "geometry"));
    static_case(&mut a);
    let map = a.call("study_map", json!({"kinds": true}));
    let card = &map["studies"][0];
    assert!(card["missing"].is_string());
    assert!(card["open_inputs"].as_array().unwrap().is_empty());
    let kinds = map["kinds"].as_array().unwrap();
    assert!(kinds.iter().any(|k| k["kind"] == "ana_case_heat"));
    let add = json!({"edit": "add", "kind": "ana_case_heat"});
    a.call("study_map_edit", add);
    let all = json!({"edit": "connect", "source": "all", "to": "Steady Heat.1"});
    a.call("study_map_edit", all);
    let after = json!({"edit": "add", "kind": "ana_case_static", "after": "Steady Heat.1"});
    a.call("study_map_edit", after);
    let map = a.call("study_map", json!({}));
    let wires = map["wires"].as_array().unwrap();
    assert!(wires.iter().any(|w| w["what"] == "temperature"));
    let back = json!({
        "edit": "join", "from": "Static.2", "to": "Steady Heat.1", "what": "temperature"
    });
    let refused = a.try_call("study_map_edit", back);
    assert!(refused.is_error && refused.text.contains("Steady Heat.1"));
    // A wire cut leaves the input open, and a command that makes a study
    // says what it waits for.
    let cut = json!({"edit": "disconnect", "to": "Steady Heat.1", "what": "mesh"});
    let said = a.call("study_map_edit", cut).to_string();
    assert!(
        said.contains("open inputs of Steady Heat.1: mesh"),
        "{said}"
    );
    run(&mut a, "ana_case_frequency");
    let said = a.call("ok", json!({})).to_string();
    assert!(
        said.contains("open inputs of Natural Frequencies.1"),
        "{said}"
    );
    a.call(
        "study_map_edit",
        json!({"edit": "open", "study": "Steady Heat.1"}),
    );
    assert_eq!(a.call("study_map", json!({}))["in_front"], false);
}

/// What a card does with a click: its dialogs, its place, its Compute.
#[test]
fn an_agent_does_what_the_cards_of_the_map_do() {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    bar(&mut a);
    a.call("new_document", json!({"kind": "analysis"}));
    ok(&mut a);
    static_case(&mut a);
    let name = "Static.1";
    let edit = |a: &mut Agent, args: Value| a.call("study_map_edit", args);
    let opened = edit(&mut a, json!({"edit": "settings", "study": name}));
    assert!(!opened["dialog"].is_null(), "{opened}");
    let mesh = json!({"edit": "step", "study": name, "step": "mesh"});
    assert_eq!(edit(&mut a, mesh)["active_command"], "ana_mesh");
    a.call("cancel", json!({}));
    let source = json!({"edit": "edit_source", "source": "geometry"});
    assert_eq!(edit(&mut a, source)["active_command"], "ana_part");
    a.call("cancel", json!({}));
    let none = json!({"edit": "step", "study": name, "step": "shaking"});
    let refused = a.try_call("study_map_edit", none);
    assert!(refused.is_error && refused.text.contains("mesh"));
    // Nothing holds it yet: Compute says so.
    let compute = json!({"edit": "compute", "study": name});
    assert!(a.try_call("study_map_edit", compute).is_error);
    a.call("cancel", json!({}));

    let to = json!({"edit": "move", "study": name, "at": [500, -40]});
    edit(&mut a, to);
    let card = |a: &mut Agent| a.call("study_map", json!({}))["studies"][0].clone();
    assert_eq!(card(&mut a)["at"], json!([500.0, -40.0]));
    assert_eq!(card(&mut a)["size"][0], 236.0);
    // Also from another document in front.
    let docs = a.call("list_documents", json!({}))["documents"].clone();
    let docs = docs.as_array().unwrap();
    let of = |kind: &str| docs.iter().find(|d| d["kind"] == kind).unwrap()["id"].clone();
    a.call("activate_document", json!({"document": of("part")}));
    let there = a.call("study_map", json!({"document": of("analysis")}));
    assert_eq!(there["studies"][0]["name"], name);
    a.call("activate_document", json!({"document": of("analysis")}));
    let nobody = json!({"edit": "move", "card": 9999, "at": [0, 0]});
    assert!(a.try_call("study_map_edit", nobody).is_error);
    edit(&mut a, json!({"edit": "arrange"}));
    assert_ne!(card(&mut a)["at"], json!([500.0, -40.0]));
    run(&mut a, "undo");
    assert_eq!(card(&mut a)["at"], json!([500.0, -40.0]));
}

/// A number below the least one is not taken, and the answer says so, given as
/// a number or as text.
#[test]
fn a_number_a_row_does_not_take_is_told() {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    bar(&mut a);
    a.call("new_document", json!({"kind": "analysis"}));
    ok(&mut a);
    run(&mut a, "ana_case_bladed_wheel");
    let key = "f_ana_wheel_modes";
    let mut give = |value: Value| {
        let r = a.call("set_field", json!({"key": key, "value": value}));
        r["notes"].to_string()
    };
    // A number leaves the row as it was; typed as text it goes to the least one.
    for (bad, holds) in [(json!(0), 3), (json!("0"), 1)] {
        let said = give(bad);
        let told = format!("'{key}' did not take 0: it holds {holds}; it takes 1 to 20");
        assert!(said.contains(&told), "{said}");
    }
    assert_eq!(give(json!(5)), "null");
}
