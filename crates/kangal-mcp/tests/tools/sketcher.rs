// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketching: padding, constraints, dragging and sketch tools.

use super::*;

#[test]
fn sketch_pad_constrain_edit_undo_save_and_load() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let state = a.state();
    assert!(
        close(state["solids"][0]["volume"].as_f64().unwrap(), 16000.0),
        "{state}"
    );
    assert_eq!(state["solids"][0]["faces"], 6);
    assert_eq!(state["solids"][0]["edges"], 12);
    assert_eq!(state["solids"][0]["vertices"], 8);
    assert_eq!(
        state["solids"][0]["bbox"],
        json!({"min": [0.0, 0.0, 0.0], "max": [40.0, 20.0, 20.0]})
    );
    let names: Vec<&str> = state["tree"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["Part1", "xy plane", "yz plane", "zx plane", "PartBody", "Pad.1", "Sketch.1"]
    );

    // Back into the sketch: a length dimension on the bottom line with the
    // quick Constraint command, placed below the line.
    let r = a.call("activate", json!({"feature": "Sketch.1"}));
    assert_eq!(r["workbench"], "sketcher");
    let state = a.state();
    let sketch = &state["sketch"];
    assert_eq!(sketch["elements"].as_array().unwrap().len(), 4);
    let bottom = sketch["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["start"][1] == 0.0 && e["end"][1] == 0.0)
        .expect("a bottom line")["id"]
        .as_u64()
        .unwrap();
    assert!(sketch["solve"]["degrees_of_freedom"].as_u64().unwrap() > 0);
    a.call("run_command", json!({"command": "constraint"}));
    let r = a.call("click_element", json!({"element": bottom}));
    assert_eq!(r["prompt"], a.server.workspace.prompt());
    a.call("sketch_hover", json!({"x": 20, "y": -8}));
    let preview = a.state()["dimension_preview"].clone();
    assert_eq!(preview["kind"], "Length");
    assert_eq!(preview["value"], 40.0);
    let r = a.call("sketch_point", json!({"x": 20, "y": -8}));
    assert_eq!(r["active_command"], Value::Null);
    let state = a.state();
    let length = state["sketch"]["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "Length")
        .expect("a length constraint")
        .clone();
    assert_eq!(length["value"], 40.0);
    assert_eq!(length["unit"], "mm");
    assert_eq!(length["label"], json!([20.0, -8.0]));

    // Double-click it, type 60.
    let r = a.call("edit_constraint", json!({"constraint": length["id"]}));
    assert_eq!(r["dialog"]["fields"][0]["key"], "f_value");
    assert_eq!(r["dialog"]["fields"][0]["value"], 40.0);
    a.call("set_field", json!({"key": "f_value", "value": 60}));
    let r = a.call("ok", json!({}));
    let changes: Vec<&str> = r["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    assert!(
        changes
            .iter()
            .any(|c| c.starts_with("solid PartBody: volume 16000") && c.contains("-> volume 24000")),
        "{changes:?}"
    );
    a.call("run_command", json!({"command": "exit_sketch"}));
    assert!(close(a.volume(), 24000.0));

    // Undo the edit.
    a.call("run_command", json!({"command": "undo"}));
    assert!(close(a.volume(), 16000.0));
    a.call("run_command", json!({"command": "redo"}));
    assert!(close(a.volume(), 24000.0));

    // Save to text, load into a fresh server: the same model.
    let text = a.try_call("get_document_text", json!({})).text;
    assert!(text.contains("\"kpart\""));
    let before = a.state();
    let mut b = Agent::new();
    let r = b.call("load_document_text", json!({"text": text}));
    assert!(r["notes"][0].as_str().unwrap().contains("loaded"), "{r}");
    let after = b.state();
    assert_eq!(before["tree"], after["tree"]);
    assert_eq!(before["solids"], after["solids"]);
    assert!(close(b.volume(), 24000.0));

    // Not a part file: a notice, reported as a tool error.
    let r = b.try_call("load_document_text", json!({"text": "{}"}));
    assert!(r.is_error);
    assert_eq!(
        r.value["notice"],
        "This is not a valid OpenKangal part file."
    );
    b.call("dismiss_notice", json!({}));
    assert_eq!(b.state()["messages"]["notice"], Value::Null);
}

#[test]
fn dialog_fields_and_the_constraint_dialog() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    // Redefine the pad: length 10, reversed.
    let r = a.call("activate", json!({"feature": "Pad.1"}));
    assert_eq!(r["active_command"], "pad");
    a.call("set_field", json!({"key": "f_length", "value": 10}));
    a.call("set_field", json!({"key": "f_reversed", "value": true}));
    assert!(close(
        a.state()["preview"]["volume"].as_f64().unwrap(),
        8000.0
    ));
    let bad = a.try_call("set_field", json!({"key": "f_length", "value": "long"}));
    assert!(bad.is_error);
    let bad = a.try_call("set_field", json!({"key": "f_nothing", "value": 1}));
    assert!(
        bad.is_error && bad.text.contains("f_length"),
        "{}",
        bad.text
    );
    a.call("ok", json!({}));
    let state = a.state();
    assert!(close(
        state["solids"][0]["volume"].as_f64().unwrap(),
        8000.0
    ));
    assert_eq!(state["solids"][0]["bbox"]["min"], json!([0.0, 0.0, -10.0]));

    // A refused OK is a tool error that keeps the dialog open.
    a.call("activate", json!({"feature": "Pad.1"}));
    a.call("set_field", json!({"key": "f_length", "value": 0}));
    let r = a.try_call("ok", json!({}));
    assert!(r.is_error);
    assert_eq!(r.value["active_command"], "pad");
    assert!(r.value["error"].is_string());
    a.call("cancel", json!({}));

    // In the sketch: two lines in the constraint dialog, an angle in degrees.
    a.call("activate", json!({"feature": "Sketch.1"}));
    a.call("click_element", json!({"element": 1}));
    a.call("click_element", json!({"element": 2, "additive": true}));
    let r = a.call("run_command", json!({"command": "constraint_dialog"}));
    let fields = r["dialog"]["fields"].as_array().unwrap();
    assert_eq!(fields[0]["filled"], "Line.1");
    assert_eq!(fields[1]["filled"], "Line.2");
    assert!(fields.iter().any(|f| f["key"] == "c_angle"));
    a.call("set_field", json!({"key": "c_angle", "value": true}));
    // The rectangle has its right angles already: the dialog asks, and the
    // angle is wanted as a size.
    let size = json!({"key": "constraint_surplus", "value": "surplus_size"});
    a.call("set_field", size);
    a.call("ok", json!({}));
    let state = a.state();
    let angle = state["sketch"]["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "Angle")
        .unwrap()
        .clone();
    assert!(
        close(angle["value"].as_f64().unwrap().abs(), 90.0),
        "{angle}"
    );
    assert_eq!(angle["unit"], "deg");
    let r = a.call("edit_constraint", json!({"constraint": angle["id"]}));
    assert_eq!(r["dialog"]["fields"][0]["type"], "angle");
    assert!(close(
        r["dialog"]["fields"][0]["value"].as_f64().unwrap(),
        90.0
    ));
    a.call("cancel", json!({}));

    // Selection boxes: clear one, the next click fills it.
    a.call("run_command", json!({"command": "constraint_dialog"}));
    let r = a.call(
        "set_field",
        json!({"key": "f_element_1", "value": "activate", "verbose": true}),
    );
    assert_eq!(r["dialog"]["fields"][0]["active"], true);
    a.call("click_point", json!({"part": "origin"}));
    let r = a.call(
        "click_point",
        json!({"part": "end", "element": 1, "verbose": true}),
    );
    assert_eq!(r["dialog"]["fields"][0]["filled"], "Origin");
    assert_eq!(r["dialog"]["fields"][1]["filled"], "Line.1 (end)");
    let r = a.call("set_field", json!({"key": "f_element_2", "value": "clear"}));
    assert_eq!(r["dialog"]["fields"][1]["filled"], Value::Null);
    a.call("cancel", json!({}));
}

#[test]
fn faces_edges_vertices_and_sketching_on_a_face() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let subs = a.call("list_subs", json!({"feature": "Pad.1"}));
    assert_eq!(subs["faces"].as_array().unwrap().len(), 6);
    assert_eq!(subs["edges"].as_array().unwrap().len(), 12);
    assert_eq!(subs["vertices"].as_array().unwrap().len(), 8);
    let top = subs["faces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["surface"]["normal"] == json!([0.0, 0.0, 1.0]))
        .unwrap()
        .clone();
    // The name carries the feature that made the face (T14-p).
    assert_eq!(top["name"], "Face(Pad.1:EndCap.1)");

    // Select it by name, then by index; Sketch takes it.
    let r = a.call(
        "click_sub",
        json!({"feature": "Pad.1", "name": "Face(EndCap.1)"}),
    );
    assert!(
        r["changes"][0]
            .as_str()
            .unwrap()
            .contains("Pad.1/Face(EndCap.1)"),
        "{r}"
    );
    // The full name list_subs gives picks the same face (the short one
    // above is still taken).
    a.call("click_empty", json!({}));
    let r = a.call(
        "click_sub",
        json!({"feature": "Pad.1", "name": "Face(Pad.1:EndCap.1)"}),
    );
    assert!(
        r["changes"][0]
            .as_str()
            .unwrap()
            .contains("Pad.1/Face(EndCap.1)"),
        "{r}"
    );
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "sketch"}));
    let r = a.call(
        "click_sub",
        json!({"feature": "Pad.1", "kind": "face", "index": top["index"]}),
    );
    assert_eq!(r["workbench"], "sketcher");
    let state = a.state();
    assert_eq!(state["sketch"]["support"], "Pad.1/Face(EndCap.1)");
    assert_eq!(state["sketch"]["plane"]["origin"][2], 20.0);
    // A circle on it, then render the sketch view and the iso view.
    a.call("run_command", json!({"command": "circle"}));
    a.call("sketch_point", json!({"x": 20, "y": 10}));
    a.call("sketch_point", json!({"x": 25, "y": 10}));
    let state = a.state();
    let circle = &state["sketch"]["elements"][0];
    assert_eq!(circle["type"], "circle");
    assert_eq!(circle["radius"], 5.0);
    let svg = a.try_call("render", json!({"view": "sketch"}));
    assert!(!svg.is_error && svg.text.starts_with("<svg") && svg.text.ends_with("</svg>"));
    assert!(
        svg.text.contains("#e07000"),
        "the sketch being edited is drawn"
    );
    let svg = a.try_call("render", json!({"view": "iso", "size": 200}));
    assert!(svg.text.contains("width=\"200\""));
    assert!(a.try_call("render", json!({"view": "sideways"})).is_error);

    // Bad indices and names are tool errors.
    assert!(
        a.try_call(
            "click_sub",
            json!({"feature": "Pad.1", "kind": "face", "index": 99})
        )
        .is_error
    );
    assert!(
        a.try_call(
            "click_sub",
            json!({"feature": "Pad.1", "name": "Face(Nope)"})
        )
        .is_error
    );
    assert!(
        a.try_call("list_subs", json!({"feature": "xy plane"}))
            .is_error
    );
}

#[test]
fn dragging_and_trap_selection() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "line"}));
    a.call("sketch_point", json!({"x": 10, "y": 10}));
    a.call("sketch_point", json!({"x": 30, "y": 10}));
    // The line came with a horizontal constraint; drag its end up and right.
    let r = a.call(
        "drag",
        json!({"targets": [{"element": 1, "part": "end", "x": 50, "y": 25}]}),
    );
    assert!(
        r["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c.as_str().unwrap().starts_with("element Line.1")),
        "{r}"
    );
    let state = a.state();
    let line = &state["sketch"]["elements"][0];
    assert!(
        (line["end"][0].as_f64().unwrap() - 50.0).abs() < 1e-3,
        "{line}"
    );
    assert!(
        (line["end"][1].as_f64().unwrap() - 25.0).abs() < 1e-3,
        "{line}"
    );
    assert!(
        close(
            line["start"][1].as_f64().unwrap(),
            line["end"][1].as_f64().unwrap()
        ),
        "horizontal holds: {line}"
    );
    a.call("run_command", json!({"command": "undo"}));
    assert_eq!(
        a.state()["sketch"]["elements"][0]["end"],
        json!([30.0, 10.0]),
        "one undo step"
    );

    // Trap selection, then delete.
    a.call("select_trapped", json!({"items": [{"element": 1}]}));
    assert_eq!(a.state()["selection"][0]["name"], "Line.1");
    a.call("run_command", json!({"command": "delete"}));
    assert_eq!(a.state()["sketch"]["elements"].as_array().unwrap().len(), 0);
    assert!(
        a.try_call(
            "drag",
            json!({"targets": [{"element": 1, "part": "end", "x": 0, "y": 0}]})
        )
        .is_error
    );
}

#[test]
fn entering_and_leaving_the_sketcher_report_the_workbench_not_every_detail() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    let enter = a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "rectangle"}));
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("sketch_point", json!({"x": 40, "y": 20}));
    let texts = |r: &Value| -> Vec<String> {
        r["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap().to_owned())
            .collect()
    };
    assert!(
        texts(&enter).iter().any(|c| c.starts_with("workbench:")),
        "{enter}"
    );

    let leave = a.call("run_command", json!({"command": "exit_sketch"}));
    let changes = texts(&leave);
    assert!(
        changes.iter().any(|c| c.starts_with("workbench:")),
        "{leave}"
    );
    assert!(
        !changes.iter().any(|c| c.starts_with("removed")),
        "leaving the Sketcher removes nothing: {leave}"
    );

    // Editing the sketch again must not report everything as added either.
    let again = a.call("activate", json!({"feature": "Sketch.1"}));
    let changes = texts(&again);
    assert!(
        changes.iter().any(|c| c.starts_with("workbench:")),
        "{again}"
    );
    assert!(
        !changes
            .iter()
            .any(|c| c.starts_with("added element") || c.starts_with("added constraint")),
        "{again}"
    );
}

#[test]
fn an_agent_types_values_into_sketch_tools_and_uses_sticky_commands() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    let r = a.try_call("set_value_field", json!({"key": "lf_h", "value": 1}));
    assert!(
        r.is_error && r.text.contains("no sketch tool"),
        "{}",
        r.text
    );

    // Sticky Line: two lines from typed values, no button pressed in between.
    let r = a.call("run_command", json!({"command": "line", "sticky": true}));
    assert_eq!(r["sticky_command"], "line");
    let fields = a.state()["value_fields"].clone();
    assert_eq!(fields[0]["key"], "lf_h");
    assert_eq!(fields[0]["locked"], false);
    for y in [0.0, 25.0] {
        a.call("set_value_field", json!({"key": "lf_h", "value": 0}));
        a.call("set_value_field", json!({"key": "lf_v", "value": y}));
        // Locked values show up as locked.
        let r = a.call("set_value_field", json!({"key": "lf_length", "value": 12}));
        assert_eq!(r["value_fields"][2]["key"], "lf_length");
        assert_eq!(r["value_fields"][2]["locked"], true);
        let r = a.call("set_value_field", json!({"key": "lf_angle", "value": 90}));
        assert_eq!(r["active_command"], "line", "sticky restarted: {r}");
    }
    let state = a.state();
    let elements = state["sketch"]["elements"].as_array().unwrap();
    assert_eq!(elements.len(), 2, "{state}");
    let kinds: Vec<_> = state["sketch"]["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["kind"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        kinds.iter().filter(|k| *k == "Length").count(),
        2,
        "{kinds:?}"
    );
    assert_eq!(
        kinds.iter().filter(|k| *k == "Angle").count(),
        2,
        "{kinds:?}"
    );
    assert_eq!(state["sticky_command"], "line");
    a.call("cancel", json!({}));
    assert_eq!(a.state()["sticky_command"], Value::Null);
    assert_eq!(a.state()["active_command"], Value::Null);

    // Grid settings are reported and set through the dialog.
    let grid = a.state()["sketch"]["grid"].clone();
    assert_eq!(grid["snap_step"], 10.0);
    a.call("run_command", json!({"command": "grid_options"}));
    a.call("set_field", json!({"key": "f_grid_primary", "value": 50}));
    let r = a.call(
        "set_field",
        json!({"key": "f_grid_graduations", "value": 5, "verbose": true}),
    );
    assert_eq!(r["dialog"]["fields"][1]["type"], "integer");
    assert_eq!(r["dialog"]["fields"][1]["value"], 5);
    a.call("ok", json!({}));
    assert_eq!(a.state()["sketch"]["grid"]["snap_step"], 10.0);
    a.call("run_command", json!({"command": "snap_to_point"}));
    assert_eq!(a.state()["sketch"]["grid"]["snap_to_point"], false);
}

#[test]
fn an_agent_draws_a_slot_with_profile_and_pads_it() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    let r = a.call("run_command", json!({"command": "profile"}));
    assert_eq!(r["active_command"], "profile");
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("sketch_point", json!({"x": 30, "y": 0}));
    // The option switches the next segment to a tangent arc; Profile goes on.
    let r = a.call("run_command", json!({"command": "profile_tangent_arc"}));
    assert_eq!(r["active_command"], "profile", "{r}");
    a.call("sketch_point", json!({"x": 30, "y": 10}));
    a.call("run_command", json!({"command": "profile_line"}));
    a.call("sketch_point", json!({"x": 0, "y": 10}));
    a.call("run_command", json!({"command": "profile_tangent_arc"}));
    let r = a.call("sketch_point", json!({"x": 0, "y": 0}));
    assert_eq!(
        r["active_command"],
        Value::Null,
        "closed on the first point"
    );
    let state = a.state();
    let elements = state["sketch"]["elements"].as_array().unwrap();
    let types: Vec<_> = elements
        .iter()
        .map(|e| e["type"].as_str().unwrap())
        .collect();
    assert_eq!(types, ["line", "arc", "line", "arc"], "{state}");
    assert_eq!(elements[1]["radius"], 5.0);
    assert_eq!(elements[1]["sweep_deg"], 180.0);
    let kinds: Vec<_> = state["sketch"]["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["kind"].as_str().unwrap().to_owned())
        .collect();
    // Both tangent arcs, and the line leaving the first arc along its end
    // direction; the closing join follows from those and is not repeated.
    assert_eq!(
        kinds.iter().filter(|k| *k == "Tangency").count(),
        3,
        "{kinds:?}"
    );
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "pad"}));
    a.call("set_field", json!({"key": "f_length", "value": 10}));
    a.call("ok", json!({}));
    let exact = (300.0 + 25.0 * std::f64::consts::PI) * 10.0;
    let volume = a.volume();
    assert!((volume - exact).abs() < 2e-3 * exact, "{volume}");
    // An open profile ends with a double-click.
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "profile"}));
    a.call("sketch_point", json!({"x": 100, "y": 0}));
    a.call("sketch_point", json!({"x": 120, "y": 5}));
    let r = a.call("sketch_double_click", json!({}));
    assert_eq!(r["active_command"], Value::Null);
    assert_eq!(a.state()["sketch"]["elements"].as_array().unwrap().len(), 1);
}

#[test]
fn an_agent_rounds_a_corner_and_quick_trims_crossing_lines() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    // A fully constrained rectangle: typed width and height from the origin.
    a.call("run_command", json!({"command": "rectangle"}));
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("set_value_field", json!({"key": "lf_width", "value": 40}));
    a.call("set_value_field", json!({"key": "lf_height", "value": 20}));

    // Corner: two elements, then the radius; one corner fits, so typing ends it.
    let r = a.call("run_command", json!({"command": "corner"}));
    assert_eq!(r["active_command"], "corner", "{r}");
    a.call("click_element", json!({"element": 1}));
    let r = a.call("click_element", json!({"element": 2}));
    assert_eq!(r["value_fields"][0]["key"], "lf_radius", "{r}");
    let r = a.call("set_value_field", json!({"key": "lf_radius", "value": 5}));
    assert_eq!(r["active_command"], Value::Null, "{r}");
    let state = a.state();
    let elements = state["sketch"]["elements"].as_array().unwrap();
    assert_eq!(elements.len(), 5, "{state}");
    assert_eq!(elements[4]["type"], "arc");
    assert_eq!(elements[4]["radius"], 5.0);
    assert_eq!(elements[0]["end"], json!([35.0, 0.0]), "{}", elements[0]);
    assert_eq!(
        state["sketch"]["solve"]["degrees_of_freedom"], 0,
        "{}",
        state["sketch"]["solve"]
    );

    // Quick Trim: two lines that cross, clicks on the pieces to delete.
    a.call("run_command", json!({"command": "line"}));
    a.call("sketch_point", json!({"x": 60, "y": 0}));
    a.call("sketch_point", json!({"x": 80, "y": 0}));
    a.call("run_command", json!({"command": "line"}));
    a.call("sketch_point", json!({"x": 70, "y": -10}));
    a.call("sketch_point", json!({"x": 70, "y": 10}));
    a.call("run_command", json!({"command": "quick_trim"}));
    let r = a.call("sketch_point", json!({"x": 75, "y": 0}));
    assert_eq!(r["active_command"], Value::Null, "{r}");
    a.call("run_command", json!({"command": "quick_trim"}));
    a.call("sketch_point", json!({"x": 70, "y": -5}));
    let state = a.state();
    let elements = state["sketch"]["elements"].as_array().unwrap();
    assert_eq!(elements.len(), 7, "{state}");
    assert_eq!(elements[5]["end"], json!([70.0, 0.0]), "{}", elements[5]);
    assert_eq!(elements[6]["start"], json!([70.0, 0.0]), "{}", elements[6]);
    assert_eq!(elements[6]["end"], json!([70.0, 10.0]), "{}", elements[6]);
    // The Modify commands start empty and leave on Esc.
    for command in ["trim", "break", "mirror", "offset", "chamfer", "rotate"] {
        let r = a.call("run_command", json!({"command": command}));
        assert_eq!(r["active_command"], command, "{r}");
        a.call("cancel", json!({}));
    }
}
