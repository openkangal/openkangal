// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points, tree operations, reference elements and axis systems.

use super::*;

#[test]
fn an_agent_places_a_point_by_coordinates() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    let r = a.call("run_command", json!({"command": "point_coordinates"}));
    assert_eq!(r["active_command"], "point_coordinates");
    let state = a.state();
    let fields = state["dialog"]["fields"].to_string();
    for key in ["tool_mode", "pc_reference", "pc_system", "pc_h", "pc_v"] {
        assert!(fields.contains(key), "{key} in {fields}");
    }
    a.call("set_field", json!({"key": "pc_h", "value": 12}));
    a.call("set_field", json!({"key": "pc_v", "value": 5}));
    let r = a.call("ok", json!({}));
    let changes = r["changes"].to_string();
    assert!(changes.contains("point"), "{changes}");
    let state = a.state();
    let elements = state["sketch"]["elements"].as_array().unwrap();
    assert_eq!(elements.len(), 1, "{state}");
    assert_eq!(elements[0]["at"], json!([12.0, 5.0]));
    // The Point tool's own mode row switches to and from it.
    a.call("run_command", json!({"command": "point"}));
    let state = a.state();
    assert!(state["tool_settings"]
        .to_string()
        .contains("point_coordinates"));
    a.call(
        "set_field",
        json!({"key": "tool_mode", "value": "point_coordinates"}),
    );
    assert_eq!(a.state()["active_command"]["id"], "point_coordinates");
}

/// A tree row of the state by feature name.
pub(super) fn tree_row(state: &Value, name: &str) -> Value {
    state["tree"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap_or_else(|| panic!("no tree row {name}"))
        .clone()
}

/// A round pocket into the padded rectangle, from the xy plane up.
pub(super) fn round_pocket(a: &mut Agent, x: f64, y: f64) {
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "circle"}));
    a.call("sketch_point", json!({"x": x, "y": y}));
    a.call("sketch_point", json!({"x": x + 3.0, "y": y}));
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "pocket"}));
    a.call("set_field", json!({"key": "f_length", "value": 5}));
    a.call("set_field", json!({"key": "f_reversed", "value": true}));
    a.call("ok", json!({}));
}

/// Tree operations (F2d-5): the generic tools drive Reorder, Deactivate,
/// Define In Work Object, Copy and Paste; the state shows the marks, the
/// in-work feature and every row's parents and children.
#[test]
fn an_agent_reorders_deactivates_and_pastes() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    round_pocket(&mut a, 10.0, 10.0);
    round_pocket(&mut a, 30.0, 10.0);
    let state = a.state();
    assert_eq!(state["failed_features"], json!([]));
    assert_eq!(tree_row(&state, "Pocket.1")["parents"], json!(["Sketch.2"]));
    assert_eq!(
        tree_row(&state, "Sketch.2")["children"],
        json!(["Pocket.1"])
    );
    // Reorder Pocket.2 after Pad.1: the selection fills the first box.
    a.call("click_empty", json!({}));
    a.call("click_feature", json!({"feature": "Pocket.2"}));
    a.call("run_command", json!({"command": "reorder"}));
    assert_eq!(
        dialog_field(&a.state(), "f_reorder_feature")["filled"],
        "Pocket.2"
    );
    a.call("click_feature", json!({"feature": "Pad.1"}));
    a.call("ok", json!({}));
    let names: Vec<String> = a.state()["tree"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["name"].as_str().map(str::to_owned))
        .filter(|n| n.starts_with("Pocket"))
        .collect();
    assert_eq!(names, ["Pocket.2", "Pocket.1"]);
    // Deactivate Pocket.1: marked, not failed.
    a.call("click_empty", json!({}));
    a.call("click_feature", json!({"feature": "Pocket.1"}));
    a.call("run_command", json!({"command": "deactivate"}));
    let state = a.state();
    assert_eq!(tree_row(&state, "Pocket.1")["deactivated"], true);
    assert!(tree_row(&state, "Pocket.2")["deactivated"].is_null());
    assert_eq!(state["failed_features"], json!([]));
    // In work on Pocket.2, the middle of PartBody.
    a.call("click_empty", json!({}));
    a.call("click_feature", json!({"feature": "Pocket.2"}));
    a.call("run_command", json!({"command": "define_in_work_object"}));
    let state = a.state();
    assert_eq!(state["in_work_object"], "Pocket.2");
    assert_eq!(tree_row(&state, "Pocket.2")["in_work"], true);
    assert_eq!(tree_row(&state, "Sketch.2")["not_applied"], true);
    // Copy and paste: the copy lands after the in-work feature.
    a.call("run_command", json!({"command": "copy"}));
    a.call("run_command", json!({"command": "paste"}));
    let state = a.state();
    assert_eq!(state["in_work_object"], "Pocket.3");
    assert_eq!(tree_row(&state, "Pocket.3")["parents"], json!(["Sketch.4"]));
    // Parents/Children: open, recentre, close.
    a.call(
        "parents_children",
        json!({"action": "open", "feature": "Pocket.3"}),
    );
    let pc = a.state()["parents_children"].clone();
    assert_eq!(pc["feature"], "Pocket.3");
    assert_eq!(pc["parents"], json!(["Sketch.4"]));
    a.call(
        "parents_children",
        json!({"action": "center", "feature": "Sketch.4"}),
    );
    assert_eq!(
        a.state()["parents_children"]["children"],
        json!(["Pocket.3"])
    );
    a.call("parents_children", json!({"action": "close"}));
    assert!(a.state()["parents_children"].is_null());
    assert!(
        a.try_call(
            "parents_children",
            json!({"action": "center", "feature": "Pad.1"})
        )
        .is_error
    );
}

#[test]
fn an_agent_builds_reference_elements_in_a_geometrical_set() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "insert_geometrical_set"}));
    a.call("ok", json!({}));
    let state = a.state();
    assert_eq!(state["geometrical_sets"][0]["name"], "Geometrical Set.1");
    assert_eq!(state["geometrical_sets"][0]["in_work"], true);
    // Two points by coordinates.
    for (x, y, z) in [(0, 0, 0), (0, 0, 50)] {
        a.call("click_empty", json!({}));
        a.call("run_command", json!({"command": "ref_point"}));
        assert_eq!(
            dialog_field(&a.state(), "f_pt_type")["value"],
            "Coordinates"
        );
        a.call("set_field", json!({"key": "f_pt_x", "value": x}));
        a.call("set_field", json!({"key": "f_pt_y", "value": y}));
        a.call("set_field", json!({"key": "f_pt_z", "value": z}));
        a.call("ok", json!({}));
    }
    // A line between them (both selected: Point-Point).
    a.call("click_empty", json!({}));
    a.call("click_feature", json!({"feature": "Point.1"}));
    a.call(
        "click_feature",
        json!({"feature": "Point.2", "additive": true}),
    );
    a.call("run_command", json!({"command": "ref_line"}));
    assert_eq!(
        dialog_field(&a.state(), "f_ln_type")["value"],
        "Point-Point"
    );
    a.call("ok", json!({}));
    // A plane: Offset from the xy plane, then changed to 15 mm.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "ref_plane"}));
    // The note says what is missing while the box is empty.
    assert!(dialog_field(&a.state(), "f_ref_state")["value"]
        .as_str()
        .unwrap()
        .contains("Reference"));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("set_field", json!({"key": "f_pl_offset", "value": 10}));
    a.call("ok", json!({}));
    a.call("activate", json!({"feature": "Plane.1"}));
    a.call(
        "set_field",
        json!({"key": "f_pl_type", "value": "Offset from plane"}),
    );
    a.call("set_field", json!({"key": "f_pl_offset", "value": 15}));
    a.call("ok", json!({}));
    let state = a.state();
    assert_eq!(
        state["geometrical_sets"][0]["members"],
        json!(["Point.1", "Point.2", "Line.1", "Plane.1"])
    );
    let p = tree_row(&state, "Point.2");
    assert_eq!(p["type"], "coordinates");
    assert_eq!(p["geometry"]["point"], json!([0.0, 0.0, 50.0]));
    assert_eq!(p["container"], "Geometrical Set.1");
    let l = tree_row(&state, "Line.1");
    assert_eq!(l["type"], "point_point");
    assert_eq!(l["first"], "Point.1");
    assert_eq!(l["geometry"]["start"], json!([0.0, 0.0, 0.0]));
    assert_eq!(l["geometry"]["end"], json!([0.0, 0.0, 50.0]));
    let pl = tree_row(&state, "Plane.1");
    assert_eq!(pl["offset"], 15.0);
    assert_eq!(pl["geometry"]["origin"], json!([0.0, 0.0, 15.0]));
    assert_eq!(pl["geometry"]["normal"], json!([0.0, 0.0, 1.0]));
    // A solid feature is refused while the set is in work.
    a.call("click_empty", json!({}));
    let r = a.try_call("run_command", json!({"command": "pad"}));
    assert!(
        r.is_error && r.text.contains("geometrical set"),
        "{}",
        r.text
    );
    assert!(a.state()["active_command"].is_null());
}

#[test]
fn an_agent_makes_an_axis_system_and_uses_its_parts_and_the_origin_arrows() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    // A point, then an axis system on it with X along the part's Y arrow.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "ref_point"}));
    a.call("set_field", json!({"key": "f_pt_z", "value": 20}));
    a.call("ok", json!({}));
    a.call("click_empty", json!({}));
    let r = a.call("run_command", json!({"command": "axis_system"}));
    assert_eq!(r["active_command"], "axis_system");
    a.call("click_feature", json!({"feature": "Point.1"}));
    // The next box, X axis, is active: the part's Y arrow.
    a.call("click_frame", json!({"part": "y"}));
    a.call("ok", json!({}));
    let state = a.state();
    let row = tree_row(&state, "Axis System.1");
    assert_eq!(row["kind"], "axis_system");
    assert_eq!(row["type"], "standard");
    assert_eq!(row["origin"], "Point.1");
    assert_eq!(row["x_axis"], "Y Axis");
    assert_eq!(row["geometry"]["origin"], json!([0.0, 0.0, 20.0]));
    assert_eq!(row["geometry"]["x"], json!([0.0, 1.0, 0.0]));
    assert_eq!(row["geometry"]["y"], json!([-1.0, 0.0, 0.0]));
    assert_eq!(row["geometry"]["z"], json!([0.0, 0.0, 1.0]));
    assert_eq!(row["parts"][4], "xy");
    // A rotation about the Z arrow of the part origin, picked by an agent.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "part_rotation"}));
    a.call("click_frame", json!({"part": "z"}));
    assert_eq!(dialog_field(&a.state(), "f_rot_axis")["filled"], "Z Axis");
    a.call("ok", json!({}));
    assert_eq!(tree_row(&a.state(), "Rotate.1")["axis"], "Z Axis");
    // A scaling about the system's xy plane.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "part_scaling"}));
    a.call(
        "click_frame",
        json!({"system": "Axis System.1", "part": "xy"}),
    );
    a.call("set_field", json!({"key": "f_scale_ratio", "value": 2}));
    a.call("ok", json!({}));
    let s = tree_row(&a.state(), "Scaling.1");
    assert_eq!(s["kind"], "scaling");
    assert_eq!(s["reference"], "Axis System.1\\xy plane");
    assert_eq!(s["ratio"], 2.0);
    // A part's plane of the origin is refused: it is a feature.
    assert!(a.try_call("click_frame", json!({"part": "xy"})).is_error);
    // Selected without a command: a frame item.
    a.call("click_empty", json!({}));
    a.call(
        "click_frame",
        json!({"system": "Axis System.1", "part": "origin"}),
    );
    let sel = &a.state()["selection"][0];
    assert_eq!(sel["type"], "frame");
    assert_eq!(sel["name"], "Axis System.1\\Origin");
}
