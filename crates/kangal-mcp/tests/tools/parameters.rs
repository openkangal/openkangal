// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parameters and formulas.

use super::*;

#[test]
fn an_agent_drives_a_pad_with_parameters_and_formulas() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call(
        "add_parameter",
        json!({"kind": "Length", "name": "H", "value": 15}),
    );
    a.call("add_parameter", json!({"kind": "Angle", "value": 30}));
    let r = a.try_call("add_parameter", json!({"kind": "Length", "name": "sin"}));
    assert!(
        r.is_error && r.text.contains("cannot be a parameter name"),
        "{}",
        r.text
    );
    // A formula on the pad's length by path; the solid follows.
    a.call(
        "set_formula",
        json!({"parameter": "Pad.1\\FirstLimit\\Length", "formula": "H * 2"}),
    );
    assert!(close(a.volume(), 40.0 * 20.0 * 30.0));
    a.call("set_parameter", json!({"parameter": "H", "value": 5}));
    assert!(close(a.volume(), 40.0 * 20.0 * 10.0));
    let r = a.try_call(
        "set_parameter",
        json!({"parameter": "Pad.1\\FirstLimit\\Length", "value": 3}),
    );
    assert!(
        r.is_error && r.text.contains("driven by a formula"),
        "{}",
        r.text
    );
    let r = a.try_call(
        "set_formula",
        json!({"parameter": "H", "formula": "Angle.1 * 2"}),
    );
    assert!(r.is_error && r.text.contains("an angle"), "{}", r.text);
    // get_state: parameters, relations, and the driven numbers of a feature.
    let state = a.state();
    let user = state["parameters"]["user"].as_array().unwrap().clone();
    assert_eq!(user[0]["name"], "H");
    assert_eq!(user[0]["value"], 5.0);
    assert_eq!(user[1]["name"], "Angle.1");
    assert!(close(user[1]["value"].as_f64().unwrap(), 30.0));
    assert_eq!(
        state["parameters"]["relations"][0]["target"],
        "Pad.1\\FirstLimit\\Length"
    );
    assert_eq!(state["parameters"]["relations"][0]["formula"], "H * 2");
    let pad = state["tree"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "Pad.1")
        .unwrap()
        .clone();
    assert_eq!(pad["formulas"]["FirstLimit\\Length"], "H * 2");
    let list = a.call("list_parameters", json!({"filter": "firstlimit"}));
    let rows = list["parameters"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["formula"], "H * 2");
    assert_eq!(rows[0]["text"], "10 mm");
    // Rename keeps the formula; a formula string in a dialog row.
    a.call(
        "rename_parameter",
        json!({"parameter": "H", "name": "Height"}),
    );
    let list = a.call("list_parameters", json!({"filter": "firstlimit\\length"}));
    assert_eq!(list["parameters"][0]["formula"], "Height * 2");
    let r = a.call("activate", json!({"feature": "Pad.1"}));
    let row = dialog_field(&r, "f_length");
    assert_eq!(row["formula"], "Height * 2");
    let r = a.try_call("set_field", json!({"key": "f_length", "value": 12}));
    assert!(r.is_error, "a driven row refuses a number");
    a.call(
        "set_field",
        json!({"key": "f_length", "value": "Height + 1in"}),
    );
    a.call("ok", json!({}));
    assert!(close(a.volume(), 40.0 * 20.0 * 30.4));
    let r = a.try_call("delete_parameter", json!({"parameter": "Height"}));
    assert!(r.is_error, "what reads it is told first");
    a.call(
        "delete_parameter",
        json!({"parameter": "Height", "readers": "delete"}),
    );
    let state = a.state();
    assert!(state["parameters"]["relations"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(state["parameters"]["user"].as_array().unwrap().len(), 1);
    a.call("run_command", json!({"command": "undo"}));
    let list = a.call("list_parameters", json!({"user_only": true}));
    assert_eq!(list["parameters"].as_array().unwrap().len(), 2);
}

/// T10-o: set_formula and set_parameter say what they did, as other edit
/// tools do: the formula and the value in the notes, the relation and the
/// parameters among the changes, also when the driven value does not change.
#[test]
fn set_formula_reports_the_formula_and_what_it_drove() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let r = a.call(
        "add_parameter",
        json!({"kind": "Length", "name": "H", "value": 5}),
    );
    let changes = r["changes"].to_string();
    assert!(changes.contains("added parameter H: 5 mm"), "{r}");
    // The pad is 10 long: a formula giving 10 changes no feature, yet the
    // reply names the relation it made.
    let r = a.call(
        "set_formula",
        json!({"parameter": "Pad.1\\FirstLimit\\Length", "formula": "H * 2"}),
    );
    let note = r["notes"][0].as_str().unwrap();
    assert!(
        note.contains("Pad.1\\FirstLimit\\Length = H * 2") && note.contains("now 10 mm"),
        "{r}"
    );
    let changes = r["changes"].to_string();
    assert!(
        changes.contains("added formula Formula.1") && changes.contains("H * 2 (10 mm)"),
        "{r}"
    );
    // A new value of H: the parameter, the relation and the solid change.
    let r = a.call("set_parameter", json!({"parameter": "H", "value": 7}));
    assert_eq!(r["notes"][0], "H is now 7 mm", "{r}");
    let changes = r["changes"].to_string();
    assert!(changes.contains("parameter H: 5 mm -> 7 mm"), "{r}");
    assert!(changes.contains("(14 mm)"), "{r}");
    assert!(changes.contains("solid PartBody: volume"), "{r}");
    // Removing the formula keeps the value and says so.
    let r = a.call(
        "set_formula",
        json!({"parameter": "Pad.1\\FirstLimit\\Length", "formula": ""}),
    );
    assert_eq!(
        r["notes"][0], "removed the formula of Pad.1\\FirstLimit\\Length; it keeps 14 mm",
        "{r}"
    );
    assert!(
        r["changes"]
            .to_string()
            .contains("removed formula Formula.1"),
        "{r}"
    );
}

#[test]
fn several_parameters_are_set_in_one_step_with_one_update() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    for (name, value) in [("H", 15), ("K", 2), ("Free", 1)] {
        let new = json!({"kind": "Length", "name": name, "value": value});
        a.call("add_parameter", new);
    }
    a.call(
        "set_formula",
        json!({"parameter": "Pad.1\\FirstLimit\\Length", "formula": "H + K"}),
    );
    let updates = |a: &Agent| a.server.workspace.update_count();
    let before = updates(&a);
    let r = a.call(
        "set_parameter",
        json!({"values": {"H": 20, "K": 5, "Free": "H / 2"}}),
    );
    assert_eq!(updates(&a), before + 1, "computed once");
    assert_eq!(r["notes"].as_array().unwrap().len(), 3, "{r}");
    assert!(close(a.volume(), 40.0 * 20.0 * 25.0));
    // One is refused: none is set, and each refused one is named.
    let r = a.try_call(
        "set_parameter",
        json!({"values": {"H": 1, "Nowhere": 3, "K": "a b"}}),
    );
    assert!(r.is_error, "{}", r.text);
    assert!(
        r.text.contains("Nowhere") && r.text.contains("K: "),
        "{}",
        r.text
    );
    let driven = json!({"values": {"H": 1, "Pad.1\\FirstLimit\\Length": 3}});
    let r = a.try_call("set_parameter", driven);
    assert!(
        r.is_error && r.text.contains("driven by a formula"),
        "{}",
        r.text
    );
    assert!(close(a.volume(), 40.0 * 20.0 * 25.0));
    // The journal makes the same again, and one Undo takes all back.
    let s = &mut a.server.workspace;
    let mut again = kangal_core::session::Session::new();
    again.replay(&s.journal());
    assert_eq!(again.cx.doc.state.parameters, s.cx.doc.state.parameters);
    a.call("run_command", json!({"command": "undo"}));
    assert!(close(a.volume(), 40.0 * 20.0 * 17.0));
}
