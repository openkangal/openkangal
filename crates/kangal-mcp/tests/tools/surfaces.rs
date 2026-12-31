// SPDX-License-Identifier: AGPL-3.0-or-later
//! Open bodies, surfaces, wireframe and curves.

use super::*;

#[test]
fn a_part_with_extracts_lists_its_sheet_wire_and_points_apart_from_the_solids() {
    // The sample `extract`: a plate with a bore, an Extract of its top face,
    // one of two top edges and one of two corners (no command makes an
    // Extract yet; a document that holds one loads through the generic path).
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../kangal-core/tests/samples/extract.kpart"
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut a = Agent::new();
    a.call("load_document_text", json!({"text": text}));
    let state = a.state();
    assert_eq!(state["solids"].as_array().unwrap().len(), 1, "{state}");
    let sheets = state["sheets"].as_array().unwrap();
    assert_eq!(sheets.len(), 1, "{state}");
    let sheet = &sheets[0];
    let area = 2400.0 - 64.0 * std::f64::consts::PI;
    assert!(close(sheet["area"].as_f64().unwrap(), area), "{sheet}");
    assert!(close(
        sheet["boundary_length"].as_f64().unwrap(),
        200.0 + 16.0 * std::f64::consts::PI
    ));
    assert_eq!(sheet["faces"], 1);
    let wires = state["wires"].as_array().unwrap();
    assert_eq!(wires.len(), 1, "{state}");
    assert_eq!(wires[0]["edges"], 2);
    let points = state["points"].as_array().unwrap();
    assert_eq!(points.len(), 1, "{state}");
    assert_eq!(points[0]["points"].as_array().unwrap().len(), 2);
    let tree = state["tree"].to_string();
    assert!(tree.contains("Extract.1"), "{tree}");
    assert!(tree.contains("\"sheet\""), "{tree}");
}

/// G3: list_subs gives an open body's kind and tells a sheet's free edges
/// from the solid's shared ones; click_sub selects a sheet's face, a
/// wire's curve and a point by kind and index, as it does on solids.
#[test]
fn list_subs_and_click_sub_take_the_elements_of_open_bodies() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../kangal-core/tests/samples/extract.kpart"
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut a = Agent::new();
    a.call("load_document_text", json!({"text": text}));
    let kinds = |a: &mut Agent, f: &str| {
        let subs = a.call("list_subs", json!({"feature": f}));
        let free = subs["edges"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["free"] == true)
            .count();
        (subs["kind"].clone(), free, subs)
    };
    let (kind, free, _) = kinds(&mut a, "PartBody");
    assert_eq!((kind, free), (json!("solid"), 0));
    // The top face with the bore: its outer four edges and the circle are
    // all its boundary.
    let (kind, free, sheet) = kinds(&mut a, "Extract.1");
    assert_eq!(kind, "sheet");
    assert_eq!(free, sheet["edges"].as_array().unwrap().len(), "{sheet}");
    assert!(free >= 5, "{sheet}");
    let (kind, _, wire) = kinds(&mut a, "Extract.2");
    assert_eq!(kind, "wire");
    assert_eq!(wire["faces"].as_array().unwrap().len(), 0);
    assert_eq!(wire["edges"].as_array().unwrap().len(), 2);
    let (kind, _, points) = kinds(&mut a, "Extract.3");
    assert_eq!(kind, "points");
    assert_eq!(points["vertices"].as_array().unwrap().len(), 2);

    for (feature, kind, index) in [
        ("Extract.1", "face", 0),
        ("Extract.2", "edge", 1),
        ("Extract.3", "vertex", 1),
    ] {
        a.call("click_empty", json!({}));
        a.call(
            "click_sub",
            json!({"feature": feature, "kind": kind, "index": index}),
        );
        let selection = a.state()["selection"].clone();
        assert_eq!(selection.as_array().unwrap().len(), 1, "{selection}");
        assert_eq!(selection[0]["type"], kind, "{selection}");
        assert_eq!(selection[0]["feature"], feature, "{selection}");
    }
}

/// S1 (G4): an agent draws an open profile and a profile beside an axis,
/// and makes surfaces of them with the surface-design tools by name: the sheets are
/// listed with their areas, in a geometrical set of their own.
#[test]
fn an_agent_extrudes_and_revolves_open_profiles_into_surfaces() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    for ((x0, y0), (x1, y1)) in [((0, 0), (0, 30)), ((0, 30), (40, 30))] {
        a.call("run_command", json!({"command": "line"}));
        a.call("sketch_point", json!({"x": x0, "y": y0}));
        a.call("sketch_point", json!({"x": x1, "y": y1}));
    }
    a.call("run_command", json!({"command": "exit_sketch"}));
    let r = a.call("run_command", json!({"command": "gsd_extrude"}));
    assert_eq!(r["active_command"], "gsd_extrude", "{r}");
    a.call("set_field", json!({"key": "f_gsd_limit1", "value": 10}));
    a.call("ok", json!({}));
    let state = a.state();
    let sheets = state["sheets"].as_array().unwrap();
    assert_eq!(sheets.len(), 1, "{state}");
    assert!(close(sheets[0]["area"].as_f64().unwrap(), 700.0), "{state}");
    assert_eq!(state["solids"].as_array().unwrap().len(), 0, "{state}");
    let tree = state["tree"].to_string();
    assert!(tree.contains("Extrude.1"), "{tree}");
    assert!(tree.contains("Geometrical Set.1"), "{tree}");
    assert!(tree.contains("surface_extrude"), "{tree}");
    // A wall line beside the sketch's axis, revolved all round.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "yz plane"}));
    a.call("run_command", json!({"command": "line"}));
    a.call("sketch_point", json!({"x": 10, "y": 0}));
    a.call("sketch_point", json!({"x": 10, "y": 20}));
    a.call("run_command", json!({"command": "axis"}));
    a.call("sketch_point", json!({"x": 0, "y": -5}));
    a.call("sketch_point", json!({"x": 0, "y": 25}));
    a.call("run_command", json!({"command": "exit_sketch"}));
    let r = a.call("run_command", json!({"command": "gsd_revolve"}));
    assert_eq!(r["active_command"], "gsd_revolve", "{r}");
    a.call("ok", json!({}));
    let state = a.state();
    let sheets = state["sheets"].as_array().unwrap();
    assert_eq!(sheets.len(), 2, "{state}");
    let tube = 2.0 * std::f64::consts::PI * 10.0 * 20.0;
    assert!(
        sheets
            .iter()
            .any(|s| close(s["area"].as_f64().unwrap(), tube)),
        "{state}"
    );
}

/// Wireframe (S1b): a duct path through reference points with rounded
/// bends, and the circle where a plane cuts a revolved tube.
#[test]
fn an_agent_draws_a_duct_path_and_cuts_a_bottle() {
    let mut a = Agent::new();
    for (x, y, z) in [(0, 0, 0), (40, 0, 0), (40, 40, 0), (40, 40, 30)] {
        a.call("click_empty", json!({}));
        a.call("run_command", json!({"command": "ref_point"}));
        a.call("set_field", json!({"key": "f_pt_x", "value": x}));
        a.call("set_field", json!({"key": "f_pt_y", "value": y}));
        a.call("set_field", json!({"key": "f_pt_z", "value": z}));
        a.call("ok", json!({}));
    }
    a.call("click_empty", json!({}));
    let r = a.call("run_command", json!({"command": "gsd_polyline"}));
    assert_eq!(r["active_command"], "gsd_polyline", "{r}");
    for p in ["Point.1", "Point.2", "Point.3", "Point.4"] {
        a.call("click_feature", json!({"feature": p}));
    }
    a.call("set_field", json!({"key": "f_gsd_radius", "value": 5}));
    a.call("ok", json!({}));
    let state = a.state();
    let wires = state["wires"].as_array().unwrap();
    assert_eq!(wires.len(), 1, "{state}");
    assert_eq!(wires[0]["feature"], "Polyline.1", "{state}");
    assert_eq!(wires[0]["edges"], 5, "{state}");
    // Two right-angle bends of radius 5: each cuts 10 of straight run and
    // adds a quarter circle.
    let length = wires[0]["length"].as_f64().unwrap();
    let expected = 110.0 - 20.0 + 5.0 * std::f64::consts::PI;
    assert!((length - expected).abs() < 1e-3, "{state}");
    // A tube revolved about the sketch axis, cut by a plane 5 above xy.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "yz plane"}));
    a.call("run_command", json!({"command": "line"}));
    a.call("sketch_point", json!({"x": 10, "y": 0}));
    a.call("sketch_point", json!({"x": 10, "y": 20}));
    a.call("run_command", json!({"command": "axis"}));
    a.call("sketch_point", json!({"x": 0, "y": -5}));
    a.call("sketch_point", json!({"x": 0, "y": 25}));
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "gsd_revolve"}));
    a.call("ok", json!({}));
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "ref_plane"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("set_field", json!({"key": "f_pl_offset", "value": 5}));
    a.call("ok", json!({}));
    a.call("click_empty", json!({}));
    let r = a.call("run_command", json!({"command": "gsd_intersection"}));
    assert_eq!(r["active_command"], "gsd_intersection", "{r}");
    a.call("click_feature", json!({"feature": "Revolute.1"}));
    a.call("click_feature", json!({"feature": "Plane.1"}));
    a.call("ok", json!({}));
    let state = a.state();
    let ring = state["wires"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["feature"] == "Intersect.1")
        .cloned()
        .unwrap_or_else(|| panic!("{state}"));
    let length = ring["length"].as_f64().unwrap();
    assert!(
        (length - 20.0 * std::f64::consts::PI).abs() < 1e-6,
        "{state}"
    );
}

/// Join (S1c): a tube and the disc of its bottom sewn into one cup.
#[test]
fn an_agent_joins_a_tube_and_its_bottom_into_a_cup() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "zx plane"}));
    a.call("run_command", json!({"command": "circle"}));
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("sketch_point", json!({"x": 30, "y": 0}));
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "gsd_extrude"}));
    a.call("set_field", json!({"key": "f_gsd_limit1", "value": 40}));
    a.call("ok", json!({}));
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "line"}));
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("sketch_point", json!({"x": 30, "y": 0}));
    a.call("run_command", json!({"command": "axis"}));
    a.call("sketch_point", json!({"x": 0, "y": -5}));
    a.call("sketch_point", json!({"x": 0, "y": 25}));
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "gsd_revolve"}));
    a.call("ok", json!({}));
    a.call("click_empty", json!({}));
    let r = a.call("run_command", json!({"command": "gsd_join"}));
    assert_eq!(r["active_command"], "gsd_join", "{r}");
    a.call("click_feature", json!({"feature": "Extrude.1"}));
    a.call("click_feature", json!({"feature": "Revolute.1"}));
    a.call("ok", json!({}));
    let state = a.state();
    let sheets = state["sheets"].as_array().unwrap();
    let cup = sheets
        .iter()
        .find(|s| s["feature"] == "Join.1")
        .unwrap_or_else(|| panic!("{state}"));
    let pi = std::f64::consts::PI;
    let area = 2.0 * pi * 30.0 * 40.0 + pi * 900.0;
    assert!(
        (cup["area"].as_f64().unwrap() - area).abs() < 1e-6,
        "{state}"
    );
    assert_eq!(cup["closed"], false, "{state}");
    let tree = state["tree"].to_string();
    assert!(tree.contains("\"join\""), "{tree}");
    assert!(tree.contains("merging_distance"), "{tree}");
}

/// Points are reported as points (trial L6): the v38 part's Extract of two
/// vertices is a point result with its count, never a solid of volume 0.
#[test]
fn point_results_are_points_with_a_count_not_solids() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../kangal-core/tests/samples/extract.kpart"
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut a = Agent::new();
    let r = a.call("load_document_text", json!({"text": text}));
    let changes = r["changes"].to_string();
    assert!(!changes.contains("solid Extract.3"), "{r}");
    let state = a.state();
    let solids: Vec<&Value> = state["solids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["feature"])
        .collect();
    assert_eq!(solids, [&json!("PartBody")], "{state}");
    let points = state["points"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["feature"] == "Extract.3")
        .expect("Extract.3 is a point result")
        .clone();
    assert_eq!(points["kind"], "points");
    assert_eq!(points["count"], 2);
    assert_eq!(points["points"].as_array().unwrap().len(), 2);
    assert!(points["volume"].is_null(), "{points}");
}

/// AR5 (core-trial M1): an agent draws 3D splines through points it typed,
/// with no sketch: reference points by coordinates, the Spline's Points box
/// filled by name in one `set_field`, closed by its row. Two rims of a lamp
/// shade (a round foot, a wavy top) make a Multi-sections surface, and an
/// edit of one point's height reaches the rim through the update.
#[test]
fn an_agent_draws_lamp_shade_rims_as_splines_through_typed_points() {
    let mut a = Agent::new();
    let rim = |a: &mut Agent, first: usize, radius: f64, z: &dyn Fn(usize) -> f64| {
        let mut names = Vec::new();
        for k in 0..6 {
            let t = k as f64 * std::f64::consts::TAU / 6.0;
            a.call("click_empty", json!({}));
            a.call("run_command", json!({"command": "ref_point"}));
            a.call(
                "set_field",
                json!({"key": "f_pt_x", "value": radius * t.cos()}),
            );
            a.call(
                "set_field",
                json!({"key": "f_pt_y", "value": radius * t.sin()}),
            );
            a.call("set_field", json!({"key": "f_pt_z", "value": z(k)}));
            a.call("ok", json!({}));
            names.push(format!("Point.{}", first + k));
        }
        a.call("click_empty", json!({}));
        let r = a.call("run_command", json!({"command": "gsd_spline"}));
        assert_eq!(r["active_command"], "gsd_spline");
        a.call("set_field", json!({"key": "f_gsd_points", "value": names}));
        a.call(
            "set_field",
            json!({"key": "f_gsd_close_spline", "value": true}),
        );
        let state = a.state();
        assert_eq!(
            dialog_field(&state, "f_gsd_points")["filled"],
            "6 elements",
            "{state}"
        );
        a.call("ok", json!({}));
    };
    rim(&mut a, 1, 60.0, &|_| 0.0);
    rim(&mut a, 7, 35.0, &|k| if k % 2 == 0 { 80.0 } else { 90.0 });
    let state = a.state();
    let names: Vec<&str> = state["tree"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["name"].as_str())
        .collect();
    assert!(
        names.contains(&"Spline.1") && names.contains(&"Spline.2"),
        "{names:?}"
    );
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "gsd_multi_sections"}));
    a.call("click_feature", json!({"feature": "Spline.1"}));
    a.call("click_feature", json!({"feature": "Spline.2"}));
    a.call("ok", json!({}));
    let state = a.state();
    assert!(
        state["failed_features"]
            .as_array()
            .is_none_or(|f| f.is_empty()),
        "{state}"
    );
    // The shade: one open sheet from the 60 mm rim to the wavy 35 mm one,
    // as high as the highest point of the top rim.
    let shade = |state: &serde_json::Value| -> serde_json::Value {
        state["sheets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|sh| sh["feature"] == "Multi-sections Surface.1")
            .unwrap_or_else(|| panic!("no shade sheet: {}", state["sheets"]))
            .clone()
    };
    let sheet = shade(&state);
    let top = sheet["bbox"]["max"][2].as_f64().unwrap();
    assert!((top - 90.0).abs() < 1.0, "{sheet}");
    let width = sheet["bbox"]["max"][0].as_f64().unwrap();
    assert!((width - 60.0).abs() < 1.0, "{sheet}");
    assert!(sheet["area"].as_f64().unwrap() > 1000.0, "{sheet}");
    // Typed points drive the rims: one crest raised to 100 mm raises the
    // shade's top with it.
    a.call("activate", json!({"feature": "Point.8"}));
    a.call("set_field", json!({"key": "f_pt_z", "value": 100}));
    a.call("ok", json!({}));
    let state = a.state();
    assert!(
        state["failed_features"]
            .as_array()
            .is_none_or(|f| f.is_empty()),
        "{state}"
    );
    let sheet = shade(&state);
    assert!(
        sheet["bbox"]["max"][2].as_f64().unwrap() > top + 8.0,
        "{sheet}"
    );
}

/// A box that takes no plane says so: the agent must not read "done" and
/// go on with an empty profile.
#[test]
fn a_box_that_does_not_take_a_name_is_reported() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "line"}));
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("sketch_point", json!({"x": 40, "y": 0}));
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "gsd_extrude"}));
    let r = a.try_call(
        "set_field",
        json!({"key": "f_profile", "value": "xy plane"}),
    );
    assert!(r.text.contains("xy plane"), "{}", r.text);
    assert!(r.text.contains("f_profile"), "{}", r.text);
    // What the box takes goes in without a word about it.
    let r = a.try_call(
        "set_field",
        json!({"key": "f_profile", "value": "Sketch.1"}),
    );
    assert!(!r.is_error, "{}", r.text);
    assert!(!r.text.contains("did not take"), "{}", r.text);
}
