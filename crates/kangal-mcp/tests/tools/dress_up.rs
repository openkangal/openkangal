// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillet, shell, thickness, chamfer and the live preview.

use super::*;

#[test]
fn an_agent_fillets_the_top_of_a_block() {
    use std::f64::consts::PI;
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let subs = a.call("list_subs", json!({"feature": "Pad.1"}));
    let top = subs["faces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["surface"]["normal"] == json!([0.0, 0.0, 1.0]))
        .unwrap()["index"]
        .clone();
    a.call("click_empty", json!({}));
    let r = a.call("run_command", json!({"command": "edge_fillet"}));
    assert_eq!(r["active_command"], "edge_fillet");
    let state = a.state();
    assert_eq!(
        dialog_field(&state, "f_fillet_objects")["filled"],
        Value::Null
    );
    let propagation = dialog_field(&state, "f_propagation");
    // A choice since CF-71 (Tangency or Minimal); Tangency by default.
    assert_eq!(propagation["type"], "choice");
    assert_eq!(propagation["value"], "Tangency");
    // The top face stands for its four edges.
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "kind": "face", "index": top}),
    );
    // Too large first: the dialog says why.
    a.call("set_field", json!({"key": "f_fillet_radius", "value": 30}));
    let note = dialog_field(&a.state(), "f_fillet_state");
    assert!(
        note["value"].as_str().unwrap().contains("does not fit"),
        "{note}"
    );
    a.call("set_field", json!({"key": "f_fillet_radius", "value": 2}));
    a.call("ok", json!({}));
    // Four edges of radius 2 around 40 x 20, mitred at the corners.
    let r = 2.0f64;
    let removed = r * r * (1.0 - PI / 4.0) * 120.0 - 4.0 * r.powi(3) * (5.0 / 3.0 - PI / 2.0);
    let v = a.volume();
    assert!(
        (v - (16000.0 - removed)).abs() < 1e-2 * removed,
        "{v} vs {}",
        16000.0 - removed
    );
    let tree = a.state()["tree"].clone();
    let fillet = tree
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "EdgeFillet.1")
        .unwrap()
        .clone();
    assert_eq!(fillet["kind"], "edge_fillet");
    assert_eq!(fillet["radius"], 2.0);
    assert_eq!(fillet["propagation"], "Tangency");
    assert_eq!(fillet["objects"].as_array().unwrap().len(), 1);
}

#[test]
fn an_agent_shells_a_block_open_at_the_top() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let subs = a.call("list_subs", json!({"feature": "Pad.1"}));
    let face_with = |n: [f64; 3]| {
        subs["faces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["surface"]["normal"] == json!(n))
            .unwrap()["index"]
            .clone()
    };
    let (top, front) = (face_with([0.0, 0.0, 1.0]), face_with([0.0, -1.0, 0.0]));
    a.call("click_empty", json!({}));
    let r = a.call("run_command", json!({"command": "shell"}));
    assert_eq!(r["active_command"], "shell");
    // Both boxes empty, the first active: not an error.
    let state = a.state();
    assert_eq!(
        dialog_field(&state, "f_shell_removed")["filled"],
        Value::Null
    );
    assert_eq!(
        dialog_field(&state, "f_shell_others")["filled"],
        Value::Null
    );
    assert_eq!(dialog_field(&state, "f_shell_inside")["value"], 1.0);
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "kind": "face", "index": top}),
    );
    a.call("set_field", json!({"key": "f_shell_inside", "value": 2}));
    // The front wall 4 thick: the other box, then its thickness.
    a.call(
        "set_field",
        json!({"key": "f_shell_others", "value": "activate"}),
    );
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "kind": "face", "index": front}),
    );
    a.call(
        "set_field",
        json!({"key": "f_shell_other_thickness", "value": 4}),
    );
    // Too thick first: the dialog says why.
    a.call("set_field", json!({"key": "f_shell_inside", "value": 25}));
    let note = dialog_field(&a.state(), "f_shell_state");
    assert!(
        note["value"].as_str().unwrap().contains("do not fit"),
        "{note}"
    );
    a.call("set_field", json!({"key": "f_shell_inside", "value": 2}));
    a.call("ok", json!({}));
    // 40 x 20 x 20; the cavity 36 x 14 x 18.
    let v = a.volume();
    let expected = 16000.0 - 36.0 * 14.0 * 18.0;
    assert!((v - expected).abs() < 1e-6, "{v} vs {expected}");
    let tree = a.state()["tree"].clone();
    let shell = tree
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "Shell.1")
        .unwrap()
        .clone();
    assert_eq!(shell["kind"], "shell");
    assert_eq!(shell["inside"], 2.0);
    assert_eq!(shell["outside"], 0.0);
    assert_eq!(shell["removed"].as_array().unwrap().len(), 1);
    assert_eq!(shell["others"][0]["thickness"], 4.0);
}

#[test]
fn an_agent_thickens_and_thins_a_block() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let subs = a.call("list_subs", json!({"feature": "Pad.1"}));
    let face_with = |n: [f64; 3]| {
        subs["faces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["surface"]["normal"] == json!(n))
            .unwrap()["index"]
            .clone()
    };
    let (top, front) = (face_with([0.0, 0.0, 1.0]), face_with([0.0, -1.0, 0.0]));
    a.call("click_empty", json!({}));
    let r = a.call("run_command", json!({"command": "thickness"}));
    assert_eq!(r["active_command"], "thickness");
    // Both boxes empty, the first active: not an error.
    let state = a.state();
    assert_eq!(
        dialog_field(&state, "f_thickness_faces")["filled"],
        Value::Null
    );
    assert_eq!(
        dialog_field(&state, "f_thickness_others")["filled"],
        Value::Null
    );
    assert_eq!(dialog_field(&state, "f_thickness_value")["value"], 1.0);
    // The top up by 3.
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "kind": "face", "index": top}),
    );
    a.call("set_field", json!({"key": "f_thickness_value", "value": 3}));
    // The front in by 2: the other box, then its thickness.
    a.call(
        "set_field",
        json!({"key": "f_thickness_others", "value": "activate"}),
    );
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "kind": "face", "index": front}),
    );
    a.call(
        "set_field",
        json!({"key": "f_thickness_other_value", "value": -25}),
    );
    // Too far first: the dialog says why.
    let note = dialog_field(&a.state(), "f_thickness_state");
    assert!(
        note["value"].as_str().unwrap().contains("does not fit"),
        "{note}"
    );
    a.call(
        "set_field",
        json!({"key": "f_thickness_other_value", "value": -2}),
    );
    a.call("ok", json!({}));
    // 40 x 20 x 20 becomes 40 x 18 x 23.
    let v = a.volume();
    let expected = 40.0 * 18.0 * 23.0;
    assert!((v - expected).abs() < 1e-6, "{v} vs {expected}");
    let tree = a.state()["tree"].clone();
    let thickness = tree
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "Thickness.1")
        .unwrap()
        .clone();
    assert_eq!(thickness["kind"], "thickness");
    assert_eq!(thickness["thickness"], 3.0);
    assert_eq!(thickness["faces"].as_array().unwrap().len(), 1);
    assert_eq!(thickness["others"][0]["thickness"], -2.0);
}

/// T10-r: a chamfer's preview reports the exact volume OK then commits;
/// a pad's preview (a tool mesh) stays approximate.
#[test]
fn a_chamfer_preview_reports_the_volume_ok_commits() {
    let mut a = Agent::new();
    // A plate 80 x 50 x 20 with a bore of diameter 20.
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "rectangle"}));
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("sketch_point", json!({"x": 80, "y": 50}));
    a.call("run_command", json!({"command": "circle"}));
    a.call("sketch_point", json!({"x": 40, "y": 25}));
    a.call("sketch_point", json!({"x": 50, "y": 25}));
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "pad"}));
    a.call("set_field", json!({"key": "f_length", "value": 20}));
    assert_eq!(a.state()["preview"]["volume_approximate"], true);
    a.call("ok", json!({}));
    let subs = a.call("list_subs", json!({"feature": "Pad.1"}));
    let bore = subs["faces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["surface"]["type"] == "cylinder")
        .unwrap()["index"]
        .clone();
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "edge_chamfer"}));
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "kind": "face", "index": bore}),
    );
    a.call(
        "set_field",
        json!({"key": "f_chamfer_length1", "value": 1.5}),
    );
    let preview = a.state()["preview"].clone();
    assert_eq!(preview["volume_approximate"], false, "{preview}");
    let previewed = preview["volume"].as_f64().unwrap();
    a.call("ok", json!({}));
    let solid = a.state()["solids"][0].clone();
    assert_eq!(solid["volume_approximate"], false);
    assert_eq!(solid["volume"].as_f64().unwrap(), previewed, "{solid}");
}

#[test]
fn a_count_field_takes_a_whole_number_only() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    let r = a.call("run_command", json!({"command": "polygon", "sticky": true}));
    let sides = &r["tool_settings"]["fields"][0];
    assert_eq!(sides["key"], "polygon_sides");
    assert_eq!(sides["type"], "integer");
    assert_eq!(sides["value"], 6);
    assert_eq!(
        (sides["min"].clone(), sides["max"].clone()),
        (json!(3), json!(64))
    );
    // 8 and 8.0 are the same whole number.
    let r = a.call("set_field", json!({"key": "polygon_sides", "value": 8}));
    assert_eq!(r["tool_settings"]["fields"][0]["value"], 8);
    let r = a.call("set_field", json!({"key": "polygon_sides", "value": 5.0}));
    assert_eq!(r["tool_settings"]["fields"][0]["value"], 5);
    // A fraction is refused, and the value stays.
    let r = a.try_call("set_field", json!({"key": "polygon_sides", "value": 7.5}));
    assert!(r.is_error && r.text.contains("whole number"), "{}", r.text);
    assert_eq!(a.state()["tool_settings"]["fields"][0]["value"], 5);
    // Out of range is clamped by the command.
    let r = a.call("set_field", json!({"key": "polygon_sides", "value": 500}));
    assert_eq!(r["tool_settings"]["fields"][0]["value"], 64);
}

/// Options > General > Live preview off: an agent sees no preview until it
/// presses Preview, a changed field hides it again, OK computes anyway.
#[test]
fn an_agent_turns_live_preview_off_and_presses_preview() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("run_command", json!({"command": "options"}));
    a.call(
        "set_field",
        json!({"key": "o_live_preview", "value": false}),
    );
    a.call("ok", json!({}));

    // Redefine the pad: nothing shown, the result waits for Preview.
    let r = a.call("activate", json!({"feature": "Pad.1"}));
    assert_eq!(r["dialog"]["live_preview"], false);
    assert_eq!(r["dialog"]["preview_waiting"], true);
    assert!(a.state()["preview"].is_null());
    a.call("preview", json!({}));
    let state = a.state();
    assert!(close(state["preview"]["volume"].as_f64().unwrap(), 16000.0));
    assert_eq!(state["dialog"]["preview_waiting"], false);

    a.call("set_field", json!({"key": "f_length", "value": 5}));
    let state = a.state();
    assert!(state["preview"].is_null(), "the old preview is stale");
    assert_eq!(state["dialog"]["preview_waiting"], true);
    a.call("ok", json!({}));
    assert!(close(a.volume(), 4000.0));

    // Without a dialog there is nothing to preview.
    let r = a.try_call("preview", json!({}));
    assert!(r.is_error && r.text.contains("no dialog"), "{}", r.text);
}
