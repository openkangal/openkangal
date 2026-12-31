// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies, booleans, patterns and the elements picked on them.

use super::*;

/// Bodies and boolean features (F2c-8): PartBody (40 x 20 x 20) and Body.2
/// (x 20..60, y 5..15, z 0..30), sharing x 20..40, y 5..15, z 0..20.
fn two_bodies(a: &mut Agent) {
    padded_rectangle(a);
    let r = a.call("run_command", json!({"command": "insert_body"}));
    assert!(r["changes"].to_string().contains("Body.2"), "{r}");
    assert_eq!(a.state()["in_work_object"], "Body.2");
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "rectangle"}));
    a.call("sketch_point", json!({"x": 20, "y": 5}));
    a.call("sketch_point", json!({"x": 60, "y": 15}));
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "pad"}));
    a.call("set_field", json!({"key": "f_length", "value": 30}));
    a.call("ok", json!({}));
}

fn total_volume(a: &mut Agent) -> f64 {
    let state = a.state();
    state["solids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["volume"].as_f64().unwrap())
        .sum()
}

#[test]
fn an_agent_makes_two_bodies_and_combines_them_with_every_boolean() {
    let files = SharedStorage::default();
    let mut a = Agent::with(Server::with_storage(Box::new(files.clone())));
    two_bodies(&mut a);
    let state = a.state();
    assert_eq!(state["solids"].as_array().unwrap().len(), 2);
    let bodies = state["bodies"].as_array().unwrap();
    assert_eq!(bodies.len(), 2);
    assert_eq!(bodies[1]["name"], "Body.2");
    assert_eq!(bodies[1]["in_work"], true);
    assert_eq!(bodies[1]["features"], json!(["Sketch.2", "Pad.2"]));
    assert!(close(total_volume(&mut a), 16000.0 + 12000.0));

    // Export: every visible standalone body.
    a.call(
        "export_file",
        json!({"path": "two.stl", "format": "stl_ascii"}),
    );
    let text = String::from_utf8(files.0.borrow()["two.stl"].clone()).unwrap();
    assert!(text.contains("solid PartBody") && text.contains("solid Body.2"));

    // Measure between a face of each body: PartBody's x = 40 side and
    // Body.2's x = 60 side are 20 apart.
    let side = |a: &mut Agent, feature: &str| -> Value {
        let subs = a.call("list_subs", json!({"feature": feature}));
        subs["faces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["surface"]["normal"] == json!([1.0, 0.0, 0.0]))
            .unwrap()["index"]
            .clone()
    };
    let (s1, s2) = (side(&mut a, "Pad.1"), side(&mut a, "Pad.2"));
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "measure_between"}));
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "kind": "face", "index": s1}),
    );
    a.call(
        "click_sub",
        json!({"feature": "Pad.2", "kind": "face", "index": s2}),
    );
    assert!((reading(&a.state(), "f_m_distance", "mm") - 20.0).abs() < 1e-9);
    a.call("cancel", json!({}));

    // Each boolean through the generic tools, undone after each.
    for (command, body_key, target_key, expected, name) in [
        ("boolean_add", "f_bool_add", "f_bool_to", 24000.0, "Add.1"),
        (
            "boolean_remove",
            "f_bool_remove",
            "f_bool_from",
            12000.0,
            "Remove.1",
        ),
        (
            "boolean_intersect",
            "f_bool_intersect",
            "f_bool_to",
            4000.0,
            "Intersect.1",
        ),
        (
            "boolean_assemble",
            "f_bool_assemble",
            "f_bool_to",
            24000.0,
            "Assemble.1",
        ),
    ] {
        a.call("click_empty", json!({}));
        let r = a.call("run_command", json!({"command": command}));
        assert_eq!(r["active_command"], command);
        let state = a.state();
        assert_eq!(dialog_field(&state, body_key)["filled"], Value::Null);
        // OK with an empty box says what is missing; the dialog stays.
        let r = a.try_call("ok", json!({}));
        assert!(
            r.text.contains("Select the body to operate"),
            "{command}: {}",
            r.text
        );
        a.call("click_feature", json!({"feature": "Body.2"}));
        let state = a.state();
        assert_eq!(dialog_field(&state, body_key)["filled"], "Body.2");
        assert_eq!(dialog_field(&state, target_key)["filled"], "PartBody");
        a.call("ok", json!({}));
        let state = a.state();
        assert_eq!(state["active_command"], Value::Null, "{command}");
        assert_eq!(state["solids"].as_array().unwrap().len(), 1);
        assert!(
            close(total_volume(&mut a), expected),
            "{command}: {}",
            total_volume(&mut a)
        );
        let tree = state["tree"].as_array().unwrap();
        let row = tree.iter().find(|f| f["name"] == name).unwrap();
        assert_eq!(row["body"], "Body.2");
        let body = tree.iter().find(|f| f["name"] == "Body.2").unwrap();
        assert_eq!(body["depth"].as_u64(), row["depth"].as_u64().map(|d| d + 1));
        assert_eq!(state["bodies"][1]["operated_by"], name);
        a.call("run_command", json!({"command": "undo"}));
        assert_eq!(a.state()["solids"].as_array().unwrap().len(), 2);
    }

    // Define In Work Object on PartBody.
    a.call("click_feature", json!({"feature": "PartBody"}));
    a.call("run_command", json!({"command": "define_in_work_object"}));
    assert_eq!(a.state()["in_work_object"], "PartBody");
}

/// Mirror and patterns (F2d-3) through the generic tools only: boxes by
/// clicks and "activate" / "clear", the Parameters choice, instance counts,
/// the Remove / Restore button.
#[test]
fn an_agent_patterns_and_mirrors_a_block() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("click_empty", json!({}));
    let r = a.call("run_command", json!({"command": "rect_pattern"}));
    assert_eq!(r["active_command"], "rect_pattern");
    let state = a.state();
    assert_eq!(dialog_field(&state, "f_pat_first")["type"], "heading");
    // The last feature is the object; clearing the box copies the whole body.
    assert_eq!(dialog_field(&state, "f_pat_objects")["filled"], "Pad.1");
    a.call(
        "set_field",
        json!({"key": "f_pat_objects", "value": "clear"}),
    );
    let state = a.state();
    assert_eq!(dialog_field(&state, "f_pat_objects")["filled"], Value::Null);
    assert_eq!(
        dialog_field(&state, "f_pat_current_solid")["value"],
        "Current solid (the whole body)"
    );
    // OK before a direction says what is missing.
    let r = a.try_call("ok", json!({}));
    assert!(r.text.contains("first direction"), "{}", r.text);
    a.call(
        "set_field",
        json!({"key": "f_pat_reference1", "value": "activate"}),
    );
    a.call("click_feature", json!({"feature": "yz plane"}));
    assert_eq!(
        dialog_field(&a.state(), "f_pat_reference1")["filled"],
        "yz plane"
    );
    // Instance(s) & Length: 3 over 100 mm, 50 apart (the blocks are 40 wide).
    a.call(
        "set_field",
        json!({"key": "f_pat_mode1", "value": "Instance(s) & Length"}),
    );
    a.call("set_field", json!({"key": "f_pat_instances1", "value": 3}));
    a.call("set_field", json!({"key": "f_pat_length1", "value": 100}));
    // Instance 2 removed with the button.
    a.call("set_field", json!({"key": "f_pat_instance", "value": 2}));
    a.call("set_field", json!({"key": "f_pat_skip", "value": "press"}));
    assert_eq!(dialog_field(&a.state(), "f_pat_skipped")["value"], "2");
    a.call("ok", json!({}));
    assert!(close(a.volume(), 2.0 * 16000.0), "{}", a.volume());
    let tree = a.state()["tree"].clone();
    let row = tree
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "RectPattern.1")
        .unwrap()
        .clone();
    assert_eq!(row["kind"], "rect_pattern");
    assert_eq!(row["objects"], "current solid");
    assert_eq!(row["instances"], 3);
    assert_eq!(row["skipped"], json!([2]));
    assert_eq!(row["first"]["reference"], "yz plane");
    // A face of instance 3 is listed with its instance.
    let subs = a.call("list_subs", json!({"feature": "RectPattern.1"}));
    assert!(subs.to_string().contains("<Pad.1#3>"), "{subs}");
    // Mirror the whole result across the zx plane (y = 0): twice again.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "part_mirror"}));
    a.call("click_feature", json!({"feature": "zx plane"}));
    // The object box: activate it, take Pad.1, clear it back to the solid.
    a.call(
        "set_field",
        json!({"key": "f_mirror_objects", "value": "activate"}),
    );
    a.call("click_feature", json!({"feature": "Pad.1"}));
    assert_eq!(
        dialog_field(&a.state(), "f_mirror_objects")["filled"],
        "Pad.1"
    );
    a.call(
        "set_field",
        json!({"key": "f_mirror_objects", "value": "clear"}),
    );
    assert_eq!(
        dialog_field(&a.state(), "f_mirror_objects")["filled"],
        Value::Null
    );
    a.call("ok", json!({}));
    assert!(close(a.volume(), 4.0 * 16000.0), "{}", a.volume());
    a.call("run_command", json!({"command": "undo"}));
    assert!(close(a.volume(), 2.0 * 16000.0));
}

#[test]
fn an_agent_rotates_a_body_about_the_absolute_z_axis_without_an_axis_system() {
    // The 40 x 20 x 20 block, turned 90 degrees about Z: "Z Axis"
    // from the selection box's context menu.
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("run_command", json!({"command": "part_rotation"}));
    let bad = a.try_call("set_field", json!({"key": "f_rot_axis", "value": "W Axis"}));
    assert!(bad.is_error && bad.text.contains("Z Axis"), "{}", bad.text);
    let r = a.call("set_field", json!({"key": "f_rot_axis", "value": "Z Axis"}));
    assert_eq!(dialog_field(&r, "f_rot_axis")["filled"], "Z Axis", "{r}");
    a.call("set_field", json!({"key": "f_rot_angle", "value": 90}));
    a.call("ok", json!({}));
    let state = a.state();
    let bbox = &state["solids"][0]["bbox"];
    let (min, max) = (&bbox["min"], &bbox["max"]);
    assert!(close(min[0].as_f64().unwrap(), -20.0), "{bbox}");
    assert!(close(max[1].as_f64().unwrap(), 40.0), "{bbox}");
    assert!(close(a.volume(), 16000.0));
}

/// An arc over a chord, 32 wide and 12 high, padded by 20: what the view
/// shows of it is 0.02 lower, and that is not its size.
#[test]
fn an_agent_reads_the_size_of_a_round_body() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "yz plane"}));
    a.call("run_command", json!({"command": "arc_3pt"}));
    for (x, y) in [(-16, 0), (0, 12), (16, 0)] {
        a.call("sketch_point", json!({"x": x, "y": y}));
    }
    a.call("run_command", json!({"command": "line"}));
    for x in [-16, 16] {
        a.call("sketch_point", json!({"x": x, "y": 0}));
    }
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "pad"}));
    a.call("set_field", json!({"key": "f_length", "value": 20}));
    a.call("ok", json!({}));
    let state = a.state();
    let bbox = &state["solids"][0]["bbox"];
    let at = |end: &str, k: usize| bbox[end][k].as_f64().unwrap();
    for (k, lo, hi) in [(0, 0.0, 20.0), (1, -16.0, 16.0), (2, 0.0, 12.0)] {
        assert!((at("min", k) - lo).abs() < 1e-6, "{bbox}");
        assert!((at("max", k) - hi).abs() < 1e-6, "{bbox}");
    }
    // The round face says the same of itself.
    let subs = a.call("list_subs", json!({"feature": "Pad.1"}));
    let faces = subs["faces"].as_array().unwrap();
    let tops = faces.iter().map(|f| f["box"]["max"][2].as_f64().unwrap());
    let top = tops.fold(f64::MIN, f64::max);
    assert!((top - 12.0).abs() < 1e-6, "{top}");
}

/// Audit T12-g: list_subs gives every face, edge and vertex the name the
/// dialogs show ("Pad.1 Edge.2", numbered from 1), click_sub takes it, and
/// the fillet dialog's box then shows the very same text.
#[test]
fn list_subs_gives_the_dialog_names_and_click_sub_takes_them() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let subs = a.call("list_subs", json!({"feature": "Pad.1"}));
    for kind in ["faces", "edges", "vertices"] {
        for row in subs[kind].as_array().unwrap() {
            let word = match kind {
                "faces" => "Face",
                "edges" => "Edge",
                _ => "Vertex",
            };
            let number = row["index"].as_u64().unwrap() + 1;
            assert_eq!(row["display"], format!("Pad.1 {word}.{number}"), "{row}");
        }
    }
    // A top edge along x, picked by its display name.
    let edge = subs["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["start"][2] == 20.0 && e["end"][2] == 20.0 && e["start"][1] == 0.0)
        .expect("a top edge at y = 0")
        .clone();
    let display = edge["display"].as_str().unwrap().to_owned();
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "edge_fillet"}));
    let r = a.call("click_sub", json!({"feature": "Pad.1", "name": display}));
    assert_eq!(dialog_field(&r, "f_fillet_objects")["filled"], display);
    // The selection names it both ways.
    let bad = a.try_call(
        "click_sub",
        json!({"feature": "Pad.1", "name": "Pad.1 Edge.99"}),
    );
    assert!(bad.is_error, "{}", bad.text);
    a.call("cancel", json!({}));
    a.call("click_empty", json!({}));
    let r = a.call(
        "click_sub",
        json!({"feature": "Pad.1", "kind": "edge", "index": edge["index"]}),
    );
    assert!(r["changes"].to_string().contains("selection"), "{r}");
    let item = a.state()["selection"][0].clone();
    assert_eq!(item["display"], display, "{item}");
    assert_eq!(item["name"], edge["name"], "{item}");
}

/// An agent taps a hole, patterns the hole and reads the tap on every copy:
/// in the tree (the thread's `copies`, the pattern's `threads`) and on the
/// faces of list_subs. The thread row keeps `depth` for the nesting like
/// every row; its own depth is `thread_depth` (T14-a, T14-b, T14-s).
#[test]
fn an_agent_patterns_a_tapped_hole_and_reads_the_tap_on_every_copy() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    pocket_on_top(
        &mut a,
        &[("circle", [10.0, 10.0]), ("", [12.5, 10.0])],
        &[("f_length", json!(6))],
    );
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "thread_tap"}));
    a.call(
        "click_sub",
        json!({"feature": "Pocket.1", "name": "Face(Side.1)"}),
    );
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "name": "Face(EndCap.1)"}),
    );
    a.call("set_field", json!({"key": "f_thread_standard", "value": 1}));
    a.call(
        "set_field",
        json!({"key": "f_thread_tap_bottom", "value": 1}),
    );
    a.call("ok", json!({}));
    // The hole, twice, 20 apart along x.
    a.call("click_empty", json!({}));
    a.call("click_feature", json!({"feature": "Pocket.1"}));
    a.call("run_command", json!({"command": "rect_pattern"}));
    a.call(
        "set_field",
        json!({"key": "f_pat_reference1", "value": "activate"}),
    );
    a.call("click_feature", json!({"feature": "yz plane"}));
    a.call("set_field", json!({"key": "f_pat_instances1", "value": 2}));
    a.call("set_field", json!({"key": "f_pat_spacing1", "value": 20}));
    a.call("ok", json!({}));
    let hole = std::f64::consts::PI * 2.5 * 2.5 * 6.0;
    assert!(
        (a.volume() - (16000.0 - 2.0 * hole)).abs() < 1e-6,
        "{}",
        a.volume()
    );
    let tree = a.state()["tree"].clone();
    let row = |name: &str| {
        tree.as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == name)
            .unwrap()
            .clone()
    };
    let thread = row("Thread.1");
    assert_eq!(thread["depth"], row("Pocket.1")["depth"], "{thread}");
    assert_eq!(thread["thread_depth"], 10.0, "{thread}");
    assert_eq!(thread["threaded_length"], 6.0, "{thread}");
    assert_eq!(thread["size"], "M6", "{thread}");
    let copy = &thread["copies"][0];
    assert_eq!(copy["pattern"], "RectPattern.1", "{thread}");
    assert_eq!(copy["instance"], 2, "{thread}");
    assert_eq!(copy["start"], json!([30.0, 10.0, 20.0]), "{thread}");
    assert_eq!(thread["copies"].as_array().unwrap().len(), 1);
    let pattern = row("RectPattern.1");
    assert_eq!(pattern["threads"][0]["thread"], "Thread.1", "{pattern}");
    assert_eq!(pattern["threads"][0]["face"], copy["face"], "{pattern}");
    // The faces carry it: the hole's own and its copy's.
    let subs = a.call("list_subs", json!({"feature": "RectPattern.1"}));
    let threads: Vec<Value> = subs["faces"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f.get("thread").cloned())
        .collect();
    assert_eq!(
        threads,
        vec![
            json!({"feature": "Thread.1"}),
            json!({"feature": "Thread.1", "pattern": "RectPattern.1", "instance": 2}),
        ],
        "{subs}"
    );
}

/// Audit T16-d, T16-l, T22-b, T21-a: set_field on a selection box sets what
/// it holds. The pattern's object box comes prefilled with the last feature;
/// naming that feature again keeps it (it used to be toggled off, and the
/// pattern silently copied the whole body); `additive` adds; a list
/// replaces. Every selection row also reports its content as `value`.
#[test]
fn set_field_on_a_selection_box_sets_its_items_and_keeps_a_prefilled_one() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    round_pocket(&mut a, 10.0, 10.0);
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "rect_pattern"}));
    let state = a.state();
    let objects = dialog_field(&state, "f_pat_objects");
    assert_eq!(
        objects["filled"], "Pocket.1",
        "prefilled with the last feature"
    );
    assert_eq!(objects["value"], "Pocket.1");
    a.call(
        "set_field",
        json!({"key": "f_pat_reference1", "value": "yz plane"}),
    );
    // The first call after another box: the prefilled object stays.
    a.call(
        "set_field",
        json!({"key": "f_pat_objects", "value": "Pocket.1"}),
    );
    assert_eq!(
        dialog_field(&a.state(), "f_pat_objects")["filled"],
        "Pocket.1"
    );
    // Again, as a list: still held.
    a.call(
        "set_field",
        json!({"key": "f_pat_objects", "value": ["Pocket.1"]}),
    );
    assert_eq!(
        dialog_field(&a.state(), "f_pat_objects")["filled"],
        "Pocket.1"
    );
    // Additive: Pad.1 joins, Pocket.1 stays (two objects).
    a.call(
        "set_field",
        json!({"key": "f_pat_objects", "value": ["Pocket.1", "Pad.1"], "additive": true}),
    );
    let two = dialog_field(&a.state(), "f_pat_objects")["filled"].clone();
    assert_ne!(two, "Pocket.1", "{two}");
    assert_ne!(two, Value::Null, "{two}");
    // Without the flag the box holds exactly what is named.
    a.call(
        "set_field",
        json!({"key": "f_pat_objects", "value": "Pocket.1"}),
    );
    assert_eq!(
        dialog_field(&a.state(), "f_pat_objects")["filled"],
        "Pocket.1"
    );
    a.call("set_field", json!({"key": "f_pat_instances1", "value": 2}));
    a.call("set_field", json!({"key": "f_pat_spacing1", "value": 15}));
    a.call("ok", json!({}));
    let state = a.state();
    let row = tree_row(&state, "RectPattern.1");
    assert_eq!(row["objects"], json!(["Pocket.1"]), "{row}");
    let pocket = std::f64::consts::PI * 9.0 * 5.0;
    assert!(close(a.volume(), 16000.0 - 2.0 * pocket), "{}", a.volume());
}
