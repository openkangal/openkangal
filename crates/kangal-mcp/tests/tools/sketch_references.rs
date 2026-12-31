// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketch analysis, projections, dimensions, splines and positioned
//! sketches.

use super::*;

#[test]
fn an_agent_finds_an_open_profile_closes_it_with_sketch_analysis_and_pads() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "profile"}));
    for (x, y) in [(0, 0), (30, 0), (30, 20), (0, 20)] {
        a.call("sketch_point", json!({"x": x, "y": y}));
    }
    a.call("sketch_double_click", json!({}));

    // The report is part of the state, with names and positions.
    let state = a.state();
    let analysis = &state["sketch"]["analysis"];
    assert_eq!(analysis["usable"], false, "{analysis}");
    assert_eq!(analysis["closed_profiles"], 0);
    let problems = analysis["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1, "{analysis}");
    assert_eq!(problems[0]["kind"], "open_profile");
    assert_eq!(problems[0]["can_close"], true);
    assert_eq!(problems[0]["elements"].as_array().unwrap().len(), 3);
    let ends = problems[0]["points"].as_array().unwrap();
    assert_eq!(ends.len(), 2);
    assert!(ends.iter().any(|e| e["at"][0] == 0.0 && e["at"][1] == 0.0));

    // The tool and its buttons work through the generic tools.
    let r = a.call("run_command", json!({"command": "sketch_analysis"}));
    assert_eq!(r["active_command"], "sketch_analysis");
    let fields = r["dialog"]["fields"].as_array().unwrap();
    let list = fields.iter().find(|f| f["key"] == "f_problems").unwrap();
    assert_eq!(list["type"], "list");
    assert!(list["rows"][0]
        .as_str()
        .unwrap()
        .starts_with("Profile does not close"));
    let close_button = fields.iter().find(|f| f["key"] == "f_close").unwrap();
    assert_eq!(close_button["type"], "button");
    assert_eq!(close_button["enabled"], false);
    let r = a.try_call("set_field", json!({"key": "f_close", "value": "press"}));
    assert!(r.is_error, "a disabled button is refused: {}", r.text);
    a.call("set_field", json!({"key": "f_problems", "value": 0}));
    let r = a.call("set_field", json!({"key": "f_close", "value": "press"}));
    assert!(
        r["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c.as_str().unwrap().starts_with("added element")),
        "{r}"
    );
    let state = a.state();
    assert_eq!(state["sketch"]["analysis"]["usable"], true);
    assert_eq!(
        state["sketch"]["analysis"]["problems"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    a.call("ok", json!({}));
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "pad"}));
    a.call("set_field", json!({"key": "f_length", "value": 10}));
    a.call("ok", json!({}));
    let volume = a.volume();
    assert!(close(volume, 30.0 * 20.0 * 10.0), "{volume}");
}

/// The 2D position of model point `p` in the sketch whose state is `sketch`.
fn in_sketch(sketch: &Value, p: [f64; 3]) -> (f64, f64) {
    let plane = &sketch["plane"];
    let v = |k: &str| -> [f64; 3] {
        let a = plane[k].as_array().unwrap();
        [
            a[0].as_f64().unwrap(),
            a[1].as_f64().unwrap(),
            a[2].as_f64().unwrap(),
        ]
    };
    let (o, x, y) = (v("origin"), v("x"), v("y"));
    let d = [p[0] - o[0], p[1] - o[1], p[2] - o[2]];
    let dot = |a: [f64; 3]| d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
    (dot(x), dot(y))
}

#[test]
fn an_agent_projects_an_edge_and_snaps_onto_a_corner() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let subs = a.call("list_subs", json!({"feature": "Pad.1"}));
    let top_edge = subs["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["start"][2] == 20.0
                && e["end"][2] == 20.0
                && e["start"][1] == 0.0
                && e["end"][1] == 0.0
        })
        .expect("the top front edge")
        .clone();
    // Project 3D Elements in a sketch on the zx plane.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "zx plane"}));
    let r = a.call("run_command", json!({"command": "project_3d"}));
    assert_eq!(r["active_command"], "project_3d");
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "kind": "edge", "index": top_edge["index"]}),
    );
    a.call("ok", json!({}));
    let state = a.state();
    let line = &state["sketch"]["elements"][0];
    assert_eq!(line["type"], "line");
    assert_eq!(line["link"]["kind"], "projection");
    assert_eq!(line["link"]["broken"], false);
    assert!(
        line["link"]["source"].as_str().unwrap().contains("Pad.1"),
        "{line}"
    );
    a.call("run_command", json!({"command": "exit_sketch"}));
    // A line on the top face whose first click snaps to a corner of it.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "sketch"}));
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "name": "Face(EndCap.1)"}),
    );
    let sketch = a.state()["sketch"].clone();
    let (cx, cy) = in_sketch(&sketch, [40.0, 20.0, 20.0]);
    let (mx, my) = in_sketch(&sketch, [20.0, 10.0, 20.0]);
    a.call("run_command", json!({"command": "line"}));
    a.call(
        "sketch_point",
        json!({"x": cx + 0.3, "y": cy - 0.2, "tolerance": 1.0}),
    );
    a.call(
        "sketch_point",
        json!({"x": mx + 0.37, "y": my + 0.41, "tolerance": 0.0}),
    );
    // The snap places the line's start on the corner and nothing more: no
    // projected point, no constraint (audit T4-d, T9-b).
    let state = a.state();
    let elements = state["sketch"]["elements"].as_array().unwrap();
    assert_eq!(elements.len(), 1, "only the line: {elements:?}");
    let line = &elements[0];
    assert_eq!(line["type"], "line");
    assert!(line["link"].is_null(), "{line}");
    let start = (
        line["start"][0].as_f64().unwrap(),
        line["start"][1].as_f64().unwrap(),
    );
    assert!(
        (start.0 - cx).abs() < 1e-6 && (start.1 - cy).abs() < 1e-6,
        "{line}"
    );
    assert!(state["sketch"]["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c["kind"] != "Coincidence"));
}

/// F3-1: the Spline tool through tool calls: clicks add points, a click on
/// the first point closes it, the state lists the spline, a point is picked
/// by `point_<k>`, Pad gives the exact volume; an open spline ends with a
/// double-click; the tool library has its entry.
#[test]
fn an_agent_draws_a_closed_and_an_open_spline_and_pads_the_closed_one() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    let r = a.call("run_command", json!({"command": "spline"}));
    assert_eq!(r["active_command"], "spline");
    let blob = [
        [8.0, 6.0],
        [22.0, 3.0],
        [33.0, 9.0],
        [27.0, 16.0],
        [12.0, 15.0],
    ];
    for p in blob {
        a.call("sketch_point", json!({"x": p[0], "y": p[1]}));
    }
    let r = a.call("sketch_point", json!({"x": 8, "y": 6}));
    assert_eq!(
        r["active_command"],
        Value::Null,
        "closed on the first point"
    );
    let state = a.state();
    let e = &state["sketch"]["elements"][0];
    assert_eq!(e["type"], "spline", "{state}");
    assert_eq!(e["closed"], true);
    assert_eq!(e["points"].as_array().unwrap().len(), 5);
    let r = a.call("click_point", json!({"part": "point_2", "element": 1}));
    assert!(r.to_string().contains("point 2"), "{r}");
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "pad"}));
    a.call("set_field", json!({"key": "f_length", "value": 7}));
    a.call("ok", json!({}));
    let points: Vec<_> = blob
        .iter()
        .map(|p| kangal_core::DVec2::new(p[0], p[1]))
        .collect();
    let curve = [kangal_core::kernel::profile::Curve2::Spline {
        points,
        closed: true,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    }];
    let area = kangal_core::kernel::profile::find_loops(&curve, 1e-6)[0]
        .exact_area()
        .abs();
    let volume = a.volume();
    assert!((volume - 7.0 * area).abs() < 1e-6 * volume, "{volume}");

    // An open spline ends with a double-click.
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "spline"}));
    for p in [[100.0, 0.0], [110.0, 8.0], [125.0, 2.0]] {
        a.call("sketch_point", json!({"x": p[0], "y": p[1]}));
    }
    let r = a.call("sketch_double_click", json!({}));
    assert_eq!(r["active_command"], Value::Null);
    let state = a.state();
    let e = &state["sketch"]["elements"][0];
    assert_eq!(e["closed"], false, "{state}");
    assert_eq!(e["points"].as_array().unwrap().len(), 3);

    let help = a.call("get_tool_help", json!({"command": "spline"}));
    assert_eq!(help["command"], "spline");
    assert!(help["developer"]["files"]
        .as_array()
        .unwrap()
        .contains(&json!("crates/kangal-cmd-sketch/src/commands/spline.rs")));
}

/// Audit T12-h: Reorder, Deactivate, Activate and a sketch dimension given
/// with set_parameter name the features they moved, deactivated, activated
/// or updated, not only the solid.
#[test]
fn tree_operations_and_sketch_dimensions_name_their_features_in_the_changes() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    round_pocket(&mut a, 10.0, 10.0);
    round_pocket(&mut a, 30.0, 10.0);
    // A length dimension on the bottom line of Sketch.1.
    a.call("click_empty", json!({}));
    a.call("activate", json!({"feature": "Sketch.1"}));
    let bottom = a.state()["sketch"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["start"][1] == 0.0 && e["end"][1] == 0.0)
        .expect("a bottom line")["id"]
        .clone();
    a.call("run_command", json!({"command": "constraint"}));
    a.call("click_element", json!({"element": bottom}));
    a.call("sketch_point", json!({"x": 20, "y": -8}));
    let length = a.state()["sketch"]["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "Length")
        .expect("a length constraint")["id"]
        .clone();
    let r = a.call("run_command", json!({"command": "exit_sketch"}));
    assert!(
        !r["changes"].to_string().contains("dimension "),
        "leaving the Sketcher reports the workbench, not every detail: {r}"
    );
    // The dimension by its path: the sketch is named with its new value.
    let path = format!("Sketch.1\\Length.{length}");
    let r = a.call("set_parameter", json!({"parameter": path, "value": 50}));
    let changes = r["changes"].to_string();
    assert!(
        changes.contains(&format!(
            "dimension {}: 40 mm -> 50 mm",
            path.replace('\\', "\\\\")
        )),
        "{r}"
    );
    assert!(changes.contains("solid PartBody"), "{r}");
    // Reorder Pocket.2 after Pad.1: the move is named.
    a.call("click_empty", json!({}));
    a.call("click_feature", json!({"feature": "Pocket.2"}));
    a.call("run_command", json!({"command": "reorder"}));
    a.call("click_feature", json!({"feature": "Pad.1"}));
    let r = a.call("ok", json!({}));
    let moved: Vec<String> = r["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c.as_str())
        .filter(|c| c.starts_with("moved feature"))
        .map(str::to_owned)
        .collect();
    // Pocket.2 takes its sketch along: one line for both, and not the
    // features it passed (Sketch.2, Pocket.1), though they swapped places
    // with it just as well.
    assert_eq!(
        moved,
        ["moved features Sketch.3, Pocket.2: after Pocket.1 -> after Pad.1"],
        "{r}"
    );
    // Deactivate, then Activate Pocket.1: the feature is named each time.
    a.call("click_empty", json!({}));
    a.call("click_feature", json!({"feature": "Pocket.1"}));
    let r = a.call("run_command", json!({"command": "deactivate"}));
    let line = r["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c.as_str())
        .find(|c| c.starts_with("feature Pocket.1: "))
        .unwrap_or_else(|| panic!("Deactivate names Pocket.1: {r}"))
        .to_owned();
    assert!(line.ends_with(", deactivated"), "{line}");
    a.call("click_empty", json!({}));
    a.call("click_feature", json!({"feature": "Pocket.1"}));
    let r = a.call("run_command", json!({"command": "activate"}));
    let line = r["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c.as_str())
        .find(|c| c.starts_with("feature Pocket.1: "))
        .unwrap_or_else(|| panic!("Activate names Pocket.1: {r}"))
        .to_owned();
    assert!(
        line.contains(", deactivated -> ") && !line.ends_with(", deactivated"),
        "{line}"
    );
}

/// Audit T12-i: a Hole's positioning sketch is usable with its point; the
/// analysis does not list the point as an isolated element.
#[test]
fn a_hole_positioning_sketch_is_usable_with_its_point() {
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
        json!({"key": "f_hole_sketch", "value": "press"}),
    );
    assert_eq!(r["workbench"], "sketcher", "{r}");
    let analysis = a.state()["sketch"]["analysis"].clone();
    assert_eq!(analysis["usable"], true, "{analysis}");
    assert_eq!(analysis["positioning_points"], 1, "{analysis}");
    assert_eq!(analysis["closed_profiles"], 0, "{analysis}");
    assert_eq!(analysis["problems"], json!([]), "{analysis}");
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("ok", json!({}));
    // A lone point in an ordinary sketch is still a problem.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "yz plane"}));
    a.call("run_command", json!({"command": "point"}));
    a.call("sketch_point", json!({"x": 5, "y": 5}));
    let analysis = a.state()["sketch"]["analysis"].clone();
    assert_eq!(analysis["usable"], false, "{analysis}");
    assert_eq!(analysis["positioning_points"], 0, "{analysis}");
    assert_eq!(analysis["problems"][0]["kind"], "isolated", "{analysis}");
}

/// Package DIM: an agent dimensions two edges of a padded plate headless.
/// The dimension is made at the second pick; a sketch_point places its
/// value, or the agent's next command leaves it where the view puts it.
/// A placed value is reported where it stands and moves with its edge.
#[test]
fn an_agent_dimensions_two_edges_with_or_without_placing_the_value() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("activate", json!({"feature": "Sketch.1"}));
    let elements = a.state()["sketch"]["elements"].clone();
    let edge = |y: f64| {
        elements
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["start"][1] == y && e["end"][1] == y)
            .expect("a horizontal edge")["id"]
            .clone()
    };
    let (bottom, top) = (edge(0.0), edge(20.0));
    let distances = |a: &mut Agent| -> Vec<Value> {
        a.state()["sketch"]["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["kind"] == "Offset")
            .cloned()
            .collect()
    };
    // Without a placement: the next command ends it, the value is the
    // view's to place.
    a.call("run_command", json!({"command": "constraint"}));
    a.call("click_element", json!({"element": bottom}));
    let r = a.call("click_element", json!({"element": top}));
    assert_eq!(r["active_command"], "constraint");
    assert_eq!(
        r["prompt"],
        "Click to place the dimension (Esc leaves it where it is)"
    );
    let made = distances(&mut a);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0]["value"], 20.0);
    assert_eq!(made[0]["label"], Value::Null);
    let r = a.call("run_command", json!({"command": "line"}));
    assert_eq!(r["active_command"], "line");
    assert_eq!(distances(&mut a).len(), 1, "kept");
    a.call("cancel", json!({}));
    // Undone, then made again and placed with a point.
    a.call("run_command", json!({"command": "undo"}));
    assert!(distances(&mut a).is_empty());
    a.call("run_command", json!({"command": "constraint"}));
    a.call("click_element", json!({"element": bottom}));
    a.call("click_element", json!({"element": top}));
    a.call("sketch_hover", json!({"x": 50, "y": 10}));
    assert_eq!(a.state()["dimension_preview"]["value"], 20.0);
    let r = a.call("sketch_point", json!({"x": 50, "y": 10}));
    assert_eq!(r["active_command"], Value::Null);
    let placed = distances(&mut a);
    let label = &placed[0]["label"];
    assert!(close(label[0].as_f64().unwrap(), 50.0), "{label}");
    assert!(close(label[1].as_f64().unwrap(), 10.0), "{label}");
    // A taller plate: the value goes up with the top edge's middle, by half.
    a.call("edit_constraint", json!({"constraint": placed[0]["id"]}));
    a.call("set_field", json!({"key": "f_value", "value": 30}));
    a.call("ok", json!({}));
    let label = distances(&mut a)[0]["label"].clone();
    let elements = a.state()["sketch"]["elements"].clone();
    let top_y = elements
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == top)
        .unwrap()["start"][1]
        .as_f64()
        .unwrap();
    let bottom_y = elements
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == bottom)
        .unwrap()["start"][1]
        .as_f64()
        .unwrap();
    assert!(close(top_y - bottom_y, 30.0));
    assert!(
        close(label[1].as_f64().unwrap(), (top_y + bottom_y) / 2.0),
        "{label}"
    );
}
