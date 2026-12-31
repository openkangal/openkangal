// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solid features: pockets, shafts, measures, holes and material.

use super::*;

/// Sketch on the top face of Pad.1 (Face(EndCap.1)), draw, then Pocket.
pub(super) fn pocket_on_top(
    a: &mut Agent,
    draw: &[(&str, [f64; 2])],
    fields: &[(&str, Value)],
) -> Value {
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "sketch"}));
    let r = a.call(
        "click_sub",
        json!({"feature": "Pad.1", "name": "Face(EndCap.1)"}),
    );
    assert_eq!(r["workbench"], "sketcher", "{r}");
    for (tool, p) in draw {
        if !tool.is_empty() {
            a.call("run_command", json!({"command": tool}));
        }
        a.call("sketch_point", json!({"x": p[0], "y": p[1]}));
    }
    a.call("run_command", json!({"command": "exit_sketch"}));
    let r = a.call("run_command", json!({"command": "pocket"}));
    assert_eq!(r["active_command"], "pocket");
    for (key, value) in fields {
        a.call("set_field", json!({"key": key, "value": value}));
    }
    a.call("ok", json!({}))
}

#[test]
fn an_agent_cuts_a_pocket_and_a_through_hole_and_reads_the_faces() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    pocket_on_top(
        &mut a,
        &[("rectangle", [5.0, 5.0]), ("", [15.0, 15.0])],
        &[("f_length", json!(5))],
    );
    assert!(close(a.volume(), 16000.0 - 500.0), "{}", a.volume());
    let r = a.call("activate", json!({"feature": "Pocket.1"}));
    let ty = r["dialog"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["key"] == "f_type")
        .unwrap()
        .clone();
    assert_eq!(ty["type"], "choice");
    assert_eq!(ty["value"], "Dimension");
    a.call("cancel", json!({}));
    pocket_on_top(
        &mut a,
        &[("circle", [30.0, 10.0]), ("", [34.0, 10.0])],
        &[("f_type", json!("Up to last"))],
    );
    let hole = std::f64::consts::PI * 16.0 * 20.0;
    assert!(
        (a.volume() - (15500.0 - hole)).abs() < 2.0,
        "{}",
        a.volume()
    );
    // The faces of the one solid, by name, from any of its features.
    let subs = a.call("list_subs", json!({"feature": "Pocket.2"}));
    let names: Vec<String> = subs["faces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap().to_owned())
        .collect();
    for name in [
        "Face(Pocket.2:Side.1)",
        "Face(Pad.1:EndCap.1)",
        "Face(Pocket.1:EndCap.1)",
    ] {
        assert!(names.contains(&name.to_owned()), "{name} in {names:?}");
    }
    // The pocket floor is a face to sketch on, picked by its name.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "sketch"}));
    let r = a.call(
        "click_sub",
        json!({"feature": "Pocket.1", "name": "Face(EndCap.1)"}),
    );
    assert_eq!(r["workbench"], "sketcher");
    assert_eq!(a.state()["sketch"]["plane"]["origin"][2], 15.0);
}

/// A sketch on the xy plane with the rectangle `from`-`to` and, when
/// `axis`, the sketch's Axis along its y axis (drawn with the Axis tool).
fn revolve_sketch(a: &mut Agent, from: [f64; 2], to: [f64; 2], axis: bool) {
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "rectangle"}));
    let point = |p: [f64; 2]| json!({"x": p[0], "y": p[1], "tolerance": 0});
    a.call("sketch_point", point(from));
    a.call("sketch_point", point(to));
    if axis {
        a.call("run_command", json!({"command": "axis"}));
        a.call("sketch_point", point([0.0, -10.0]));
        a.call("sketch_point", point([0.0, 70.0]));
    }
    let r = a.call("run_command", json!({"command": "exit_sketch"}));
    assert_eq!(r["workbench"], "part_design");
}

/// T10-p: a Shaft about an axis of the part origin is described with that
/// axis, as the tree names it, in the change text too.
#[test]
fn a_shaft_about_the_origin_axis_names_it_in_the_changes() {
    let mut a = Agent::new();
    revolve_sketch(&mut a, [0.0, 0.0], [20.0, 60.0], false);
    a.call("run_command", json!({"command": "shaft"}));
    a.call("click_frame", json!({"part": "y"}));
    let r = a.call("ok", json!({}));
    let changes = r["changes"].to_string();
    assert!(
        changes.contains("added feature Shaft.1: shaft of Sketch.1 about Y Axis"),
        "{r}"
    );
    assert!(!changes.contains("Line."), "{r}");
    let tree = a.state()["tree"].clone();
    let shaft = tree
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "Shaft.1")
        .unwrap()
        .clone();
    assert_eq!(shaft["axis"], "Y Axis");
}

/// A row of the dialog in a reply: of the whole dialog, or of the rows a
/// short reply says changed.
pub(super) fn dialog_field(r: &Value, key: &str) -> Value {
    let rows = if r["dialog"]["short"] == true {
        &r["dialog"]["changed"]
    } else {
        &r["dialog"]["fields"]
    };
    rows.as_array()
        .unwrap()
        .iter()
        .find(|f| f["key"] == key)
        .unwrap_or_else(|| panic!("no field {key} in {r}"))
        .clone()
}

#[test]
fn an_agent_turns_a_shaft_and_cuts_a_groove() {
    use std::f64::consts::PI;
    let mut a = Agent::new();
    // A solid cylinder r = 20, h = 60 about the sketch's Axis, 270 degrees.
    revolve_sketch(&mut a, [0.0, 0.0], [20.0, 60.0], true);
    let r = a.call("run_command", json!({"command": "shaft"}));
    let axis = dialog_field(&r, "f_revolve_axis");
    assert_eq!(axis["type"], "selection");
    assert_eq!(axis["filled"], "Sketch.1\\Axis.5");
    assert_eq!(dialog_field(&r, "f_first_angle")["value"], 360.0);
    a.call("set_field", json!({"key": "f_first_angle", "value": 270}));
    a.call("ok", json!({}));
    let full = PI * 400.0 * 60.0;
    let v = a.volume();
    assert!((v - 0.75 * full).abs() < 5e-3 * full, "{v}");
    let tree = a.state()["tree"].clone();
    let shaft = tree
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "Shaft.1")
        .unwrap()
        .clone();
    assert_eq!(shaft["kind"], "shaft");
    assert_eq!(shaft["first_angle"], 270.0);
    assert_eq!(shaft["axis"], "Sketch.1\\Axis.5");

    // A groove whose sketch has no Axis: the Axis box waits, and the agent
    // picks a line of the profile's sketch with click_element + sketch: the
    // rectangle [10, 30] x [20, 30] about its own left side (x = 10,
    // element 4) cuts a disc of radius 20 about that line.
    revolve_sketch(&mut a, [10.0, 20.0], [30.0, 30.0], false);
    let r = a.call("run_command", json!({"command": "groove"}));
    assert_eq!(dialog_field(&r, "f_revolve_axis")["active"], true);
    assert!(
        a.state().to_string().contains("line of the profile sketch"),
        "the state says what the command waits for"
    );
    let r = a.try_call(
        "click_element",
        json!({"sketch": "Sketch.2", "element": 99}),
    );
    assert!(r.is_error, "a missing element is refused");
    a.call("click_element", json!({"sketch": "Sketch.2", "element": 4}));
    let r = a.call("ok", json!({}));
    assert!(r["changes"].to_string().contains("Groove.1"), "{r}");
    let v2 = a.volume();
    assert!(v2 < v - 100.0, "{v} -> {v2}");
    let state = a.state();
    assert!(state["tree"].to_string().contains("\"groove\""));
    assert!(
        state["tree"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["update_error"].is_null()),
        "{state}"
    );
}

/// An exact reading: its number, checked for unit and exactness.
#[track_caller]
pub(super) fn reading(r: &Value, key: &str, unit: &str) -> f64 {
    let f = dialog_field(r, key);
    assert_eq!(f["type"], "reading", "{f}");
    assert_eq!(f["unit"], unit, "{f}");
    assert_eq!(f["approximate"], false, "{f}");
    f["value"].as_f64().unwrap()
}

#[test]
fn an_agent_measures_a_plate_with_a_hole() {
    use std::f64::consts::PI;
    let mut a = Agent::new();
    // A plate 80 x 50 x 20 with a hole of diameter 20.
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
    a.call("ok", json!({}));

    // The state reports the exact volume (the display mesh gives 73726.9).
    let exact = 80.0 * 50.0 * 20.0 - PI * 100.0 * 20.0;
    let state = a.state();
    let solid = &state["solids"][0];
    assert!(
        (solid["volume"].as_f64().unwrap() - exact).abs() < 1e-6,
        "{solid}"
    );
    assert_eq!(solid["volume_approximate"], false);
    let area = 2.0 * (4000.0 - PI * 100.0) + 2.0 * 130.0 * 20.0 + 2.0 * PI * 10.0 * 20.0;
    assert!((solid["surface_area"].as_f64().unwrap() - area).abs() < 1e-6);
    assert_eq!(solid["center_of_gravity"], json!([40.0, 25.0, 10.0]));

    let subs = a.call("list_subs", json!({"feature": "Pad.1"}));
    let face = |test: &dyn Fn(&Value) -> bool| -> Value {
        subs["faces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| test(&f["surface"]))
            .unwrap()["index"]
            .clone()
    };
    let hole = face(&|s| s["type"] == "cylinder");
    let top = face(&|s| s["normal"] == json!([0.0, 0.0, 1.0]));
    let bottom = face(&|s| s["normal"] == json!([0.0, 0.0, -1.0]));
    let side = face(&|s| s["normal"] == json!([-1.0, 0.0, 0.0]));
    let click = |a: &mut Agent, index: &Value| {
        a.call(
            "click_sub",
            json!({"feature": "Pad.1", "kind": "face", "index": index}),
        )
    };

    // Measure Item: the dialog opens at once, then takes picks.
    a.call("click_empty", json!({}));
    let r = a.call("run_command", json!({"command": "measure_item"}));
    assert_eq!(r["active_command"], "measure_item");
    assert_eq!(
        dialog_field(&a.state(), "f_measure_item")["filled"],
        Value::Null
    );
    click(&mut a, &hole);
    let state = a.state();
    assert_eq!(
        dialog_field(&state, "f_m_kind")["value"],
        "Cylindrical face"
    );
    assert!((reading(&state, "f_m_radius", "mm") - 10.0).abs() < 1e-12);
    assert!((reading(&state, "f_m_area", "mm2") - 2.0 * PI * 200.0).abs() < 1e-9);
    assert_eq!(dialog_field(&state, "f_m_accuracy")["value"], "Exact");
    assert_eq!(state["overlay"]["labels"][0]["text"], "R 10 mm");
    click(&mut a, &top);
    let state = a.state();
    assert!((reading(&state, "f_m_area", "mm2") - (4000.0 - PI * 100.0)).abs() < 1e-9);
    a.call("click_feature", json!({"feature": "Pad.1"}));
    let state = a.state();
    assert!((reading(&state, "f_m_volume", "mm3") - exact).abs() < 1e-6);
    assert_eq!(
        dialog_field(&state, "f_m_volume")["text"],
        "73716.8147 mm\u{b3}"
    );
    let r = a.call("ok", json!({}));
    assert_eq!(
        r["changes"],
        json!(["active command: measure_item -> none"]),
        "measuring changes nothing in the part: {r}"
    );

    // Measure Between: the thickness, drawn as two points and a line.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "measure_between"}));
    assert_eq!(dialog_field(&a.state(), "f_m_first")["active"], true);
    click(&mut a, &top);
    assert_eq!(dialog_field(&a.state(), "f_m_second")["active"], true);
    click(&mut a, &bottom);
    let state = a.state();
    assert!((reading(&state, "f_m_distance", "mm") - 20.0).abs() < 1e-12);
    assert!((reading(&state, "f_m_dz", "mm") + 20.0).abs() < 1e-12);
    assert!(reading(&state, "f_m_angle", "deg").abs() < 1e-9);
    let overlay = &state["overlay"];
    assert_eq!(overlay["points"].as_array().unwrap().len(), 2);
    assert_eq!(overlay["lines"].as_array().unwrap().len(), 1);
    assert_eq!(overlay["labels"][0]["text"], "20 mm");
    // A new first element: the wall between the left side and the hole.
    a.call("set_field", json!({"key": "f_m_first", "value": "clear"}));
    click(&mut a, &side);
    click(&mut a, &hole);
    let state = a.state();
    assert!((reading(&state, "f_m_distance", "mm") - 30.0).abs() < 1e-9);
    // Any geometry, infinite (selection mode lists, one per box,
    // set by name): the plane of the side against the axis of the hole.
    for key in ["f_m_selection_1", "f_m_selection_2"] {
        let r = a.call(
            "set_field",
            json!({"key": key, "value": "Any geometry, infinite"}),
        );
        assert_ne!(r["isError"], true, "{r}");
    }
    let state = a.state();
    assert_eq!(dialog_field(&state, "f_m_selection_2")["index"], 1);
    assert!((reading(&state, "f_m_distance", "mm") - 40.0).abs() < 1e-9);
    for key in ["f_m_selection_1", "f_m_selection_2"] {
        a.call("set_field", json!({"key": key, "value": 0}));
    }
    let state = a.state();
    assert!((reading(&state, "f_m_distance", "mm") - 30.0).abs() < 1e-9);

    // One tool: the mode row is the first dialog row; setting it switches
    // the mode and keeps the first element (the left side).
    let row = dialog_field(&state, "tool_mode");
    assert_eq!(row["index"], 0);
    a.call(
        "set_field",
        json!({"key": "tool_mode", "value": "measure_item"}),
    );
    let state = a.state();
    assert_eq!(state["active_command"]["id"], "measure_item");
    assert_eq!(dialog_field(&state, "tool_mode")["index"], 1);
    assert_ne!(
        dialog_field(&state, "f_measure_item")["filled"],
        Value::Null
    );
    // The other id switches back without ending the dialog.
    let r = a.call("run_command", json!({"command": "measure_between"}));
    assert_eq!(r["active_command"], "measure_between");
    assert_ne!(dialog_field(&a.state(), "f_m_first")["filled"], Value::Null);
    a.call("cancel", json!({}));
    assert_eq!(a.state()["overlay"], Value::Null);
}

#[test]
fn an_agent_drills_a_counterbored_hole_at_a_point() {
    use std::f64::consts::PI;
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("click_empty", json!({}));
    let r = a.call("run_command", json!({"command": "hole"}));
    assert_eq!(dialog_field(&r, "f_hole_face")["active"], true);
    let bad = a.try_call(
        "click_sub",
        json!({"feature": "Pad.1", "name": "Face(EndCap.1)", "at": [1, 2]}),
    );
    assert!(bad.is_error, "'at' needs three numbers");
    let r = a.call(
        "click_sub",
        json!({"feature": "Pad.1", "name": "Face(EndCap.1)", "at": [10, 10, 20]}),
    );
    assert_eq!(
        dialog_field(&r, "f_hole_position")["filled"],
        "(10, 10, 20)"
    );
    a.call(
        "set_field",
        json!({"key": "f_hole_type", "value": "Counterbored"}),
    );
    a.call("set_field", json!({"key": "f_hole_diameter", "value": 6}));
    a.call("ok", json!({}));
    let removed = PI * 64.0 * 5.0 + PI * 9.0 * 5.0;
    let v = a.volume();
    assert!((v - (16000.0 - removed)).abs() < 0.5, "{v}");
    let tree = a.state()["tree"].clone();
    let hole = tree
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "Hole.1")
        .unwrap()
        .clone();
    assert_eq!(hole["kind"], "hole");
    assert_eq!(hole["type"], "Counterbored");
    assert_eq!(hole["diameter"], 6.0);
}

#[test]
fn an_agent_picks_an_m8_thread_from_the_metric_table() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "hole"}));
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "name": "Face(EndCap.1)", "at": [10, 10, 20]}),
    );
    let r = a.call(
        "set_field",
        json!({"key": "f_hole_threaded", "value": true}),
    );
    assert_eq!(dialog_field(&r, "f_thread_standard")["type"], "choice");
    assert_eq!(dialog_field(&r, "f_thread_standard")["index"], 0);
    // The size list shows once a standard is chosen; unknown names say
    // what is valid.
    let bad = a.try_call(
        "set_field",
        json!({"key": "f_thread_standard", "value": "Whitworth"}),
    );
    assert!(bad.is_error);
    let r = a.call(
        "set_field",
        json!({"key": "f_thread_standard", "value": "Metric Thick Pitch"}),
    );
    assert_eq!(dialog_field(&r, "f_thread_size")["type"], "choice");
    // The size by its name (the key of the option), or by its index.
    let r = a.call("set_field", json!({"key": "f_thread_size", "value": "M8"}));
    assert_eq!(dialog_field(&r, "f_thread_size")["value"], "M8");
    assert_eq!(dialog_field(&r, "f_thread_diameter")["value"], 8.0);
    assert_eq!(dialog_field(&r, "f_thread_pitch")["value"], 1.25);
    assert_eq!(dialog_field(&r, "f_hole_diameter")["value"], 6.75);
    let bad = a.try_call("set_field", json!({"key": "f_thread_size", "value": "M7"}));
    assert!(bad.is_error);
    // Typing the pitch leaves the table.
    let r = a.call("set_field", json!({"key": "f_thread_pitch", "value": 1.0}));
    assert_eq!(dialog_field(&r, "f_thread_standard")["index"], 0);
    a.call("ok", json!({}));
}

/// Trial T30-c: a Hole positioned by its sketch is made when its
/// positioning sketch opens (the hole and its sketch
/// appear in the tree then): that call reports the volume change, and OK
/// changes nothing more. Every call answers with the part updated.
#[test]
fn a_positioned_hole_reports_its_volume_when_its_sketch_opens() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let volume = |a: &mut Agent| a.state()["solids"][0]["volume"].as_f64().unwrap();
    let before = volume(&mut a);
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "hole"}));
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "name": "Face(EndCap.1)", "at": [10, 10, 20]}),
    );
    let press = a.call(
        "set_field",
        json!({"key": "f_hole_sketch", "value": "press"}),
    );
    let made = volume(&mut a);
    assert!(made < before - 1.0, "{before} -> {made}");
    let change = &press["volumes"][0];
    assert_eq!(change["features"], json!(["Hole.1"]), "{press}");
    assert!(
        (change["after"].as_f64().unwrap() - made).abs() < 1e-6,
        "{press}"
    );
    a.call("run_command", json!({"command": "exit_sketch"}));
    let ok = a.call("ok", json!({}));
    assert!(ok.get("volumes").is_none(), "{ok}");
    assert!((volume(&mut a) - made).abs() < 1e-9);
}

/// F3-9: an agent applies steel to a cylinder and reads its mass and
/// inertia with their units (materials.md).
#[test]
fn an_agent_applies_a_material_and_measures_the_inertia() {
    use std::f64::consts::PI;
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "circle"}));
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("sketch_point", json!({"x": 10, "y": 0}));
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "pad"}));
    a.call("set_field", json!({"key": "f_length", "value": 40}));
    a.call("ok", json!({}));

    // Apply Material: the family by name, the material by its row.
    a.call("click_empty", json!({}));
    let r = a.call("run_command", json!({"command": "apply_material"}));
    assert_eq!(r["active_command"], "apply_material");
    a.call(
        "set_field",
        json!({"key": "f_mat_family", "value": "Metal"}),
    );
    let list = dialog_field(&a.state(), "f_mat_list");
    let row = list["rows"]
        .as_array()
        .unwrap()
        .iter()
        .position(|r| r == "Steel")
        .expect("Steel is listed");
    a.call("set_field", json!({"key": "f_mat_list", "value": row}));
    a.call("ok", json!({}));
    let state = a.state();
    assert_eq!(state["materials"]["part"]["name"], "Steel");
    assert_eq!(state["materials"]["part"]["density_kg_m3"], 7850.0);
    assert_eq!(state["solids"][0]["material"], "Steel");

    // Measure Inertia on the whole part.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "measure_inertia"}));
    let state = a.state();
    let m = PI * 100.0 * 40.0 * 7850.0e-9;
    let mass = dialog_field(&state, "f_mi_mass");
    // The state JSON keeps 9 significant digits.
    assert_eq!(mass["unit"], "kg");
    assert!(
        (mass["value"].as_f64().unwrap() - m).abs() < 1e-8 * m,
        "{mass}"
    );
    let izz = dialog_field(&state, "f_mi_izz");
    assert_eq!(izz["unit"], "kg*mm2");
    let expect = m * 100.0 / 2.0;
    assert!(
        (izz["value"].as_f64().unwrap() - expect).abs() < 1e-8 * expect,
        "{izz}"
    );
    assert_eq!(dialog_field(&state, "f_mi_density")["unit"], "kg/m3");
    a.call("ok", json!({}));
}

/// Remove Face (PD1) through the tools: the faces of a pocket in the top of
/// the block, read with list_subs and clicked by name, are removed and the
/// block is whole again; the dialog opens with its boxes empty, and an
/// empty OK says what is missing.
#[test]
fn an_agent_fills_a_pocket_with_remove_face() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    pocket_on_top(
        &mut a,
        &[("rectangle", [5.0, 5.0]), ("", [15.0, 15.0])],
        &[("f_length", json!(5))],
    );
    assert!(close(a.volume(), 16000.0 - 500.0), "{}", a.volume());
    let subs = a.call("list_subs", json!({"feature": "Pocket.1"}));
    let names: Vec<String> = subs["faces"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["name"].as_str())
        .filter(|n| n.starts_with("Face(Pocket.1:"))
        .map(|n| n.replace("Pocket.1:", ""))
        .collect();
    assert_eq!(names.len(), 5, "{subs}");
    a.call("click_empty", json!({}));
    let r = a.call("run_command", json!({"command": "remove_face"}));
    assert_eq!(r["active_command"], "remove_face");
    let state = a.state();
    assert_eq!(dialog_field(&state, "f_remove_face_faces")["active"], true);
    let missing = a.try_call("ok", json!({}));
    assert!(missing.is_error, "an empty OK says what is missing");
    assert!(missing.text.contains("faces to remove"), "{}", missing.text);
    for name in &names {
        a.call("click_sub", json!({"feature": "Pocket.1", "name": name}));
    }
    a.call("ok", json!({}));
    assert!(close(a.volume(), 16000.0), "{}", a.volume());
    let subs = a.call("list_subs", json!({"feature": "Pad.1"}));
    assert_eq!(subs["faces"].as_array().unwrap().len(), 6, "{subs}");
}
