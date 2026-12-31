// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a person does in the window beside commands and dialogs
//! (docs/design/agent-parity.md): the snaps of the contextual menu and the
//! keys, rows of the tree that are no features, what is told beside a row.

use super::*;

fn line_waiting(a: &mut Agent) {
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "line"}));
    a.call("sketch_point", json!({"x": 0, "y": 10}));
    a.call("sketch_point", json!({"x": 40, "y": 10}));
    a.call("run_command", json!({"command": "line"}));
}

fn elements(a: &mut Agent) -> Vec<Value> {
    a.state()["sketch"]["elements"].as_array().unwrap().clone()
}

#[test]
fn a_point_is_held_as_the_menu_and_the_keys_hold_it() {
    let mut a = Agent::new();
    line_waiting(&mut a);
    let early = json!({"x": 5, "y": 5, "snap": "parallel"});
    assert!(a.try_call("sketch_point", early).is_error, "no segment yet");
    let unknown = json!({"x": 5, "y": 5, "snap": "nearly"});
    let r = a.try_call("sketch_point", unknown);
    assert!(r.is_error && r.text.contains("end_point"), "{}", r.text);
    // The middle of the first line, from some way off; then square to it.
    a.call("sketch_point", json!({"x": 23, "y": 14, "snap": "middle"}));
    a.call(
        "sketch_point",
        json!({"x": 26, "y": 40, "snap": "perpendicular", "snap_at": [10, 10]}),
    );
    let last = elements(&mut a).pop().unwrap();
    assert_eq!(last["start"], json!([20.0, 10.0]), "{last}");
    assert!(close(last["end"][0].as_f64().unwrap(), 20.0), "{last}");
    // Shift: beside an end, but not on it.
    a.call("run_command", json!({"command": "point"}));
    a.call(
        "sketch_point",
        json!({"x": 40.5, "y": 10, "tolerance": 2, "snap": "off"}),
    );
    let last = elements(&mut a).pop().unwrap();
    assert_eq!(last["at"], json!([40.5, 10.0]), "{last}");
    // The key is up again.
    a.call("run_command", json!({"command": "point"}));
    a.call(
        "sketch_point",
        json!({"x": 39.6, "y": 10, "tolerance": 0.5}),
    );
    let last = elements(&mut a).pop().unwrap();
    assert_eq!(last["at"], json!([40.0, 10.0]), "{last}");
    // Ctrl: held to the line it was on, however far the click lies.
    a.call("run_command", json!({"command": "point"}));
    a.call(
        "sketch_point",
        json!({"x": 25, "y": 30, "snap": "hold", "snap_at": [12, 10]}),
    );
    let last = elements(&mut a).pop().unwrap();
    assert_eq!(last["at"], json!([25.0, 10.0]), "{last}");
}

#[test]
fn a_constraint_is_switched_off_and_on() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("activate", json!({"feature": "Sketch.1"}));
    let of = |a: &mut Agent| a.state()["sketch"]["constraints"][0].clone();
    let before = of(&mut a);
    let id = before["id"].clone();
    let off = json!({"constraint": id, "active": false});
    a.call("edit_constraint", off);
    let without = of(&mut a);
    assert_ne!(without, before, "it is told");
    a.call("edit_constraint", json!({"constraint": id, "active": true}));
    assert_eq!(of(&mut a), before);
}

#[test]
fn rows_of_the_tree_that_are_no_features_open_by_name() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call(
        "add_parameter",
        json!({"kind": "Length", "name": "H", "value": 15}),
    );
    let command = |a: &mut Agent, row: &str| {
        let r = a.call("activate", json!({ "feature": row }));
        let command = r["active_command"].clone();
        a.call("cancel", json!({}));
        command
    };
    assert_eq!(command(&mut a, "H"), "formula");
    a.call("click_empty", json!({}));
    a.call("click_feature", json!({"feature": "Pad.1"}));
    a.call("run_command", json!({"command": "group"}));
    a.call("set_field", json!({"key": "f_group_name", "value": "Boss"}));
    a.call("ok", json!({}));
    assert_eq!(command(&mut a, "Boss"), "group");
    a.call("click_empty", json!({}));
    a.call("click_feature", json!({"feature": "Boss"}));
    assert_eq!(a.state()["selection"].as_array().unwrap().len(), 1);
    // The part has no material yet: there is no such row.
    // The refusal names the rows there are.
    let r = a.try_call("activate", json!({"feature": "material"}));
    assert!(r.is_error);
    assert!(r.text.contains("other rows: Boss, H"), "{}", r.text);
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "apply_material"}));
    // The first row of the list is no material.
    let list = dialog_field(&a.state(), "f_mat_list");
    let mut rows = list["rows"].as_array().unwrap().iter();
    let steel = rows.position(|r| r == "Steel").expect("Steel is listed");
    a.call("set_field", json!({"key": "f_mat_list", "value": steel}));
    a.call("ok", json!({}));
    for name in ["material", "Steel"] {
        assert_eq!(command(&mut a, name), "apply_material", "{name}");
    }
    for (name, makes, key, text) in [
        (
            "DesignTable.1",
            "know_design_table",
            "f_dt_text",
            "Size;H (mm)\nsmall;15\nlarge;20\n",
        ),
        ("Check.1", "know_check", "f_check_condition", "H >= 5mm"),
        (
            "Rule.1",
            "know_rule",
            "f_rule_body",
            "if H < 18mm {\n  W = 1mm\n} else {\n  W = 2mm\n}",
        ),
    ] {
        if makes == "know_rule" {
            a.call("add_parameter", json!({"kind": "Length", "name": "W"}));
        }
        a.call("click_empty", json!({}));
        a.call("run_command", json!({"command": makes}));
        a.call("set_field", json!({"key": key, "value": text}));
        a.call("ok", json!({}));
        assert_eq!(command(&mut a, name), makes, "{name}");
    }
}

#[test]
fn what_the_window_tells_beside_a_row_is_told() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "options"}));
    let fields = a.state()["dialog"]["fields"].clone();
    let fields = fields.as_array().unwrap();
    assert!(fields.iter().any(|f| f["help"].is_string()), "{fields:?}");
    a.call("cancel", json!({}));
    a.call("click_empty", json!({}));
    let all = a.call("list_commands", json!({"full": true}));
    let properties = all["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "object_properties");
    let properties = properties.unwrap();
    assert_eq!(properties["enabled"], false);
    let why = properties["why_not"].as_str().unwrap();
    let r = a.try_call("run_command", json!({"command": "object_properties"}));
    assert!(r.is_error && r.text.contains(why), "{}", r.text);
}

/// Tab locks the values without placing the point; Enter places it.
#[test]
fn a_value_is_held_as_with_tab() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "point"}));
    let held = |key: &str, value: f64| json!({"key": key, "value": value, "hold": true});
    a.call("set_value_field", held("lf_h", 5.0));
    a.call("set_value_field", held("lf_v", 7.0));
    assert!(elements(&mut a).is_empty());
    a.call("set_value_field", json!({"key": "lf_v", "value": 8.0}));
    assert_eq!(elements(&mut a)[0]["at"], json!([5.0, 8.0]));
}

/// The value beside the cursor, of a tube of radius 10.
#[test]
fn a_shown_curvature_is_read_at_a_point() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "circle"}));
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("sketch_point", json!({"x": 10, "y": 0}));
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "gsd_extrude"}));
    a.call("set_field", json!({"key": "f_gsd_limit1", "value": 20}));
    a.call("ok", json!({}));
    a.call("click_empty", json!({}));
    let across = |x: f64| json!({"origin": [x, 80, 5], "direction": [0, -1, 0]});
    let nothing = a.call("pick_point", across(3.0));
    assert_eq!(nothing["reading"], Value::Null, "nothing is shown yet");
    a.call("run_command", json!({"command": "gsd_curvature_analysis"}));
    a.call("click_feature", json!({"feature": "Extrude.1"}));
    let r = a.call("pick_point", across(3.0));
    let reading = r["reading"].as_str().unwrap_or_default();
    assert!(reading.contains("R 10"), "{r}");
    let beside = a.call("pick_point", across(30.0));
    assert_eq!(beside["reading"], Value::Null);
}

/// The blade of a pump, shaped by a point of its chart.
#[test]
fn a_point_of_a_chart_is_moved() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "bladed_wheel"}));
    for (key, value) in [
        ("f_bw_kind", json!(5)),
        ("f_bw_size", json!(true)),
        ("f_bw_hand", json!(true)),
        ("f_bw_hand_curve", json!(2)),
        ("f_bw_hand_add", json!(true)),
    ] {
        a.call("set_field", json!({"key": key, "value": value}));
    }
    let handle = |a: &mut Agent| {
        let chart = dialog_field(&a.state(), "f_bw_hand_chart");
        let at = |i: usize| chart["handles"][0][i].as_f64().unwrap();
        [at(0), at(1)]
    };
    let [_, y] = handle(&mut a);
    let to = format!("40; {}", y - 8.0);
    a.call(
        "set_field",
        json!({"key": "f_bw_hand_chart[#0]", "value": to}),
    );
    let [x, now] = handle(&mut a);
    assert!((x - 40.0).abs() < 1e-6 && (now - (y - 8.0)).abs() < 1e-6);
    // The chart itself takes nothing, and there is no second point.
    for key in ["f_bw_hand_chart", "f_bw_hand_chart[#3]"] {
        let r = a.try_call("set_field", json!({"key": key, "value": "40; 60"}));
        assert!(r.is_error, "{key}: {}", r.text);
    }
}

/// A part opened in its place in a product, and back by the product's name.
#[test]
fn the_name_of_the_product_leads_back_to_it() {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    padded_rectangle(&mut a);
    a.call("save_file", json!({"path": "asm/Plate.kpart"}));
    a.call("new_document", json!({"kind": "product"}));
    let paths = json!(["asm/Plate.kpart"]);
    a.call("insert_components", json!({ "paths": paths }));
    a.call("activate", json!({"feature": "Plate.1"}));
    assert!(a.try_call("list_components", json!({})).is_error);
    let product = a.state()["document"]["in_product"].clone();
    assert!(product.is_string());
    a.call("activate", json!({ "feature": product }));
    let back = a.call("list_components", json!({}));
    assert_eq!(back["components"][0]["instance"], "Plate.1");
    assert_eq!(a.state()["document"]["in_product"], Value::Null);
}

/// The word on notices is for the person: an agent is told of it, and
/// nothing it does closes it.
#[test]
fn the_first_word_on_notices_is_told_and_waits_for_a_person() {
    let mut a = Agent::new();
    assert_eq!(a.state()["first_word_on_notices"], false, "no window");
    a.server.workspace.set_site_live(true);
    let window = kangal_core::interface::program_window::ProgramWindow {
        size: [1280.0, 800.0],
        maximized: false,
        screen: None,
    };
    let interface = a.server.workspace.interface_mut();
    interface.note_program_window(Some(window));
    assert_eq!(a.state()["first_word_on_notices"], true);
    a.try_call("dismiss_notice", json!({}));
    a.try_call("answer", json!({"answer": "yes"}));
    a.try_call("answer_recovery", json!({"answer": "later"}));
    a.call("run_command", json!({"command": "sketch"}));
    assert_eq!(a.state()["first_word_on_notices"], true);
    a.server.workspace.told_of_notices();
    assert_eq!(a.state()["first_word_on_notices"], false);
}
