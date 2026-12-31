// SPDX-License-Identifier: AGPL-3.0-or-later
//! Generative Texture through tool calls only, like an agent: a bracket
//! filled with a gyroid, its expression read and set, Convert to Mesh and a
//! watertight STL export (docs/design/implicit-core.md §11).

use kangal_mcp::Server;
use serde_json::{json, Value};
use std::collections::HashMap;

kangal_commands::install_for_tests!();

struct Agent {
    server: Server,
    next_id: i64,
}

impl Agent {
    fn new() -> Agent {
        let mut a = Agent {
            server: Server::new(),
            next_id: 0,
        };
        a.server.handler.answers.limit_to(0);
        a.rpc("initialize", json!({"protocolVersion": "2025-06-18"}));
        a
    }

    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let msg = json!({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params});
        serde_json::from_str(&self.server.handle(&msg.to_string()).unwrap()).unwrap()
    }

    /// The reply's text parsed as JSON (or as a string), or the refusal.
    fn try_call(&mut self, name: &str, args: Value) -> Result<Value, String> {
        let r = self.rpc("tools/call", json!({"name": name, "arguments": args}));
        assert!(r["error"].is_null(), "{name}: protocol error {r}");
        let text = r["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned();
        if r["result"]["isError"].as_bool().unwrap() {
            Err(text)
        } else {
            Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
        }
    }

    fn call(&mut self, name: &str, args: Value) -> Value {
        self.try_call(name, args.clone())
            .unwrap_or_else(|e| panic!("{name} {args} failed: {e}"))
    }

    fn run(&mut self, command: &str) -> Value {
        self.call("run_command", json!({"command": command}))
    }

    fn field(&mut self, key: &str, value: Value) -> Value {
        self.call("set_field", json!({"key": key, "value": value}))
    }

    fn state(&mut self) -> Value {
        self.call("get_state", json!({}))
    }

    /// The `meshes` row of feature `name` in get_state.
    fn mesh(&mut self, name: &str) -> Value {
        let state = self.state();
        state["meshes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["feature"] == name)
            .unwrap_or_else(|| panic!("no mesh {name}: {}", state["meshes"]))
            .clone()
    }
}

/// The 60 x 30 x 20 bracket with a bore of radius 5, by sketch and pad.
fn bracket(a: &mut Agent) -> f64 {
    a.run("sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.run("rectangle");
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("sketch_point", json!({"x": 60, "y": 30}));
    a.run("circle");
    a.call("sketch_point", json!({"x": 15, "y": 15}));
    a.call("sketch_point", json!({"x": 20, "y": 15}));
    a.run("exit_sketch");
    a.run("pad");
    a.field("f_length", json!(20));
    a.call("ok", json!({}));
    let state = a.state();
    state["solids"][0]["volume"].as_f64().expect("one solid")
}

/// Is a binary STL watertight: corners welded where they are the same
/// point, every edge used once each way?
fn watertight(stl: &[u8]) -> bool {
    let n = u32::from_le_bytes(stl[80..84].try_into().unwrap()) as usize;
    assert_eq!(stl.len(), 84 + 50 * n);
    let mut ids: HashMap<&[u8], usize> = HashMap::new();
    let mut directed: HashMap<(usize, usize), usize> = HashMap::new();
    for t in 0..n {
        let rec = &stl[84 + 50 * t..84 + 50 * (t + 1)];
        let c: Vec<usize> = (0..3)
            .map(|k| {
                let next = ids.len();
                *ids.entry(&rec[12 + 12 * k..24 + 12 * k]).or_insert(next)
            })
            .collect();
        for k in 0..3 {
            *directed.entry((c[k], c[(k + 1) % 3])).or_default() += 1;
        }
    }
    n > 0
        && directed
            .iter()
            .all(|(&(a, b), &uses)| uses == 1 && directed.get(&(b, a)) == Some(&1))
}

#[test]
fn an_agent_fills_a_bracket_with_a_gyroid_and_exports_a_watertight_stl() {
    let mut a = Agent::new();
    let solid = bracket(&mut a);
    assert!(solid > 30000.0, "{solid}");

    // TPMS Fill: the dialog opens with its empty box; the body by name.
    let r = a.run("gt_tpms_fill");
    assert_eq!(r["active_command"], "gt_tpms_fill");
    a.field("f_gt_input", json!("clear"));
    a.call("click_feature", json!({"feature": "PartBody"}));
    a.field("f_gt_type", json!("Gyroid"));
    a.field("f_gt_cell", json!(10));
    a.field("f_gt_wall", json!(1));
    a.field("f_gt_skin", json!(2));
    a.call("ok", json!({}));

    // get_state: the fill as a mesh body with its generator and readings.
    let fill = a.mesh("TPMS Fill.1");
    assert_eq!(fill["kind"], "implicit");
    assert_eq!(fill["generator"], "tpms_fill:gyroid");
    assert_eq!(fill["params"]["Cell"], 10.0);
    assert_eq!(fill["watertight"], true, "{fill}");
    assert!(fill["triangles"].as_u64().unwrap() > 1000);
    let filled = fill["volume"].as_f64().unwrap();
    assert!(
        filled < 0.8 * solid && filled > 0.2 * solid,
        "{filled} of {solid}"
    );
    assert!(fill["bbox"]["min"].is_array());

    // The expression: read from the tree row, set through the dialog's
    // Expression row; a bad one is refused in words.
    let state = a.state();
    let row = state["tree"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "TPMS Fill.1")
        .cloned()
        .expect("the tree row");
    let graph = row["graph"].as_str().unwrap().to_owned();
    assert!(
        graph.contains("gyroid@1") && graph.contains("\"params\""),
        "{graph}"
    );
    a.call("activate", json!({"feature": "TPMS Fill.1"}));
    let refused = a
        .try_call("set_field", json!({"key": "f_gt_graph", "value": "{ nope"}))
        .unwrap_err();
    assert!(refused.contains("not JSON"), "{refused}");
    let thinner = graph.replace("\"Wall\":1.0", "\"Wall\":0.8");
    assert_ne!(thinner, graph);
    a.field("f_gt_graph", json!(thinner));
    a.call("ok", json!({}));
    let graphed = a.mesh("TPMS Fill.1");
    assert_eq!(graphed["generator"], "graph");
    assert!(graphed["volume"].as_f64().unwrap() < filled);

    // Convert to Mesh to 0.2 mm, dual contouring. The fill just made is
    // selected, so the dialog opens with it in its box (a click on it now
    // would take it out again); cleared, a click puts it back.
    let r = a.run("gt_convert_mesh");
    let source = r["dialog"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["key"] == "f_gt_source")
        .cloned()
        .unwrap_or_else(|| panic!("no source box: {r}"));
    assert_eq!(source["filled"], "TPMS Fill.1", "{source}");
    a.field("f_gt_source", json!("clear"));
    let r = a.call("click_feature", json!({"feature": "TPMS Fill.1"}));
    assert_eq!(r["dialog"]["changed"][0]["key"], "f_gt_source", "{r}");
    assert_eq!(r["dialog"]["changed"][0]["filled"], "TPMS Fill.1", "{r}");
    a.field("f_gt_tolerance", json!(0.2));
    a.field("f_gt_method", json!(0));
    a.call("ok", json!({}));
    let conv = a.mesh("Mesh Conversion.1");
    assert_eq!(conv["kind"], "mesh_conversion");
    assert_eq!(conv["watertight"], true, "{conv}");
    assert_eq!(conv["manifold"], true, "{conv}");
    assert!(conv["deviation"].as_f64().unwrap() <= 0.2 + 1e-9);

    // Export: binary STL as base64, watertight.
    let r = a.call(
        "export_file",
        json!({"format": "stl_binary", "body": "Mesh Conversion.1"}),
    );
    let note = r["notes"][0].as_str().unwrap();
    let stl = kangal_mcp::base64::decode(note.rsplit("base64: ").next().unwrap()).unwrap();
    assert_eq!(
        u32::from_le_bytes(stl[80..84].try_into().unwrap()) as u64,
        conv["triangles"].as_u64().unwrap()
    );
    assert!(watertight(&stl), "the exported STL is watertight");

    // Too fine for the limits: refused in words, nothing added.
    a.run("gt_convert_mesh");
    a.call("click_feature", json!({"feature": "TPMS Fill.1"}));
    a.field("f_gt_tolerance", json!(0.001));
    let refused = a.try_call("ok", json!({})).unwrap_err();
    assert!(refused.contains("Too fine"), "{refused}");
    a.call("cancel", json!({}));
}

/// Lattice Fill through tool calls (§12): an octet lattice graded by the
/// distance from the bore, its grading set with set_field and click_sub,
/// the new parameters in get_state, and a 3MF export holding beams.
#[test]
fn an_agent_fills_a_bracket_with_a_graded_lattice_and_exports_3mf_beams() {
    let mut a = Agent::new();
    let solid = bracket(&mut a);
    let r = a.run("gt_lattice_fill");
    assert_eq!(r["active_command"], "gt_lattice_fill");
    a.field("f_gt_input", json!("clear"));
    a.call("click_feature", json!({"feature": "PartBody"}));
    a.field("f_gt_type", json!("Octet truss"));
    a.field("f_gt_cell", json!(8));
    a.field("f_gt_radius", json!(1.0));
    a.field("f_gt_skin", json!(1.5));
    // By the bore's face: the faces box opens empty and active, no error.
    a.field("f_gt_grade", json!("By distance from faces"));
    let subs = a.call("list_subs", json!({"feature": "Pad.1"}));
    let bore = subs["faces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["surface"]["type"] == "cylinder")
        .unwrap_or_else(|| panic!("no bore: {subs}"))["index"]
        .as_u64()
        .unwrap();
    let r = a.call(
        "click_sub",
        json!({"feature": "Pad.1", "kind": "face", "index": bore}),
    );
    assert!(r.to_string().contains("f_gt_faces"), "{r}");
    a.field("f_gt_radius_far", json!(0.5));
    a.field("f_gt_range", json!(8));
    a.call("ok", json!({}));
    let fill = a.mesh("Lattice Fill.1");
    assert_eq!(fill["generator"], "lattice_fill:octet");
    assert_eq!(fill["params"]["RadiusFar"], 0.5);
    assert_eq!(fill["params"]["Range"], 8.0);
    assert_eq!(fill["watertight"], true, "{fill}");
    let v = fill["volume"].as_f64().unwrap();
    assert!(v < 0.8 * solid && v > 0.1 * solid, "{v} of {solid}");

    // 3MF: the Beam Lattice extension with beams of both radii.
    let r = a.call(
        "export_file",
        json!({"format": "3mf", "body": "Lattice Fill.1"}),
    );
    let note = r["notes"][0].as_str().unwrap();
    let zip = kangal_mcp::base64::decode(note.rsplit("base64: ").next().unwrap()).unwrap();
    let model = String::from_utf8_lossy(&zip).to_string();
    assert!(model.contains("beamlattice/2017/02"), "no beam namespace");
    let beams: Vec<&str> = model
        .lines()
        .filter(|l| l.starts_with("<b:beam "))
        .collect();
    assert!(beams.len() > 100, "{}", beams.len());
    // Radii from 1 on the bore (beams stop half the skin, 0.75 mm, from
    // it) down to 0.5 from 8 mm away.
    let r1: Vec<f64> = beams
        .iter()
        .map(|l| {
            let at = l.find(" r1=\"").unwrap() + 5;
            let end = l[at..].find('"').unwrap();
            l[at..at + end].parse().unwrap()
        })
        .collect();
    assert!(r1.iter().all(|r| (0.5..=1.0).contains(r)), "{r1:?}");
    assert!(r1.iter().any(|&r| r > 0.9));
    assert!(r1.contains(&0.5));
}

/// The name of the last row of the tree.
fn last_row(a: &mut Agent) -> String {
    let state = a.state();
    state["tree"].as_array().unwrap().last().unwrap()["name"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// A plane `offset` above the plane `of`.
fn plane(a: &mut Agent, of: &str, offset: f64) -> String {
    a.call("click_empty", json!({}));
    a.run("ref_plane");
    a.call("click_feature", json!({"feature": of}));
    a.field("f_pl_offset", json!(offset));
    a.call("ok", json!({}));
    last_row(a)
}

/// A sketch on `support` holding the rectangle from `p` to `q`.
fn rectangle_on(a: &mut Agent, support: &str, p: [f64; 2], q: [f64; 2]) {
    a.call("click_empty", json!({}));
    a.run("sketch");
    a.call("click_feature", json!({"feature": support}));
    a.run("rectangle");
    a.call("sketch_point", json!({"x": p[0], "y": p[1]}));
    a.call("sketch_point", json!({"x": q[0], "y": q[1]}));
    a.run("exit_sketch");
}

/// I3b acceptance part through tool calls only: an 80 x 50 x 20 mounting
/// plate filled with a gyroid inside a 1.5 mm skin, kept solid 2 mm around
/// its four M6 bolt positions, then drilled with a Hole and a 2 x 2 pattern
/// of it, pocketed, padded and the pad mirrored, all on the fill, and
/// converted to a watertight STL (docs/design/implicit-core.md §13).
#[test]
fn an_agent_drills_pockets_and_pads_a_gyroid_filled_mounting_plate() {
    use std::time::Instant;
    let mut a = Agent::new();
    let t = Instant::now();
    a.run("sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.run("rectangle");
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("sketch_point", json!({"x": 80, "y": 50}));
    a.run("exit_sketch");
    a.run("pad");
    a.field("f_length", json!(20));
    a.call("ok", json!({}));

    // The bolt positions as a body of four 6.6 mm cylinders.
    a.call("click_empty", json!({}));
    a.run("insert_body");
    a.run("sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    for (x, y) in [(10, 10), (70, 10), (10, 40), (70, 40)] {
        a.run("circle");
        a.call("sketch_point", json!({"x": x, "y": y}));
        a.call("sketch_point", json!({"x": f64::from(x) + 3.3, "y": y}));
    }
    a.run("exit_sketch");
    a.run("pad");
    a.field("f_length", json!(20));
    a.call("ok", json!({}));

    // The fill, its keep-out zone the bolt body grown by a 2 mm sleeve.
    a.call("click_empty", json!({}));
    a.run("gt_tpms_fill");
    a.field("f_gt_input", json!("clear"));
    a.call("click_feature", json!({"feature": "PartBody"}));
    a.field("f_gt_type", json!("Gyroid"));
    a.field("f_gt_cell", json!(10));
    a.field("f_gt_wall", json!(1));
    a.field("f_gt_skin", json!(1.5));
    a.field("f_gt_keep_out", json!("activate"));
    a.call("click_feature", json!({"feature": "Body.2"}));
    a.field("f_gt_sleeve", json!(2));
    let t_fill = Instant::now();
    a.call("ok", json!({}));
    let fill_time = t_fill.elapsed();
    let fill = a.mesh("TPMS Fill.1");
    assert_eq!(fill["params"]["Sleeve"], 2.0, "{fill}");
    assert_eq!(fill["watertight"], true, "{fill}");
    let filled = fill["volume"].as_f64().unwrap();
    assert!(filled < 0.7 * 80000.0, "{filled}");

    // The fill's set in work: the Part Design tools act on the fill.
    a.call("click_feature", json!({"feature": "TPMS Fill.1"}));
    a.run("define_in_work_object");
    let top = plane(&mut a, "xy plane", 20.0);
    a.call("click_empty", json!({}));
    a.run("hole");
    a.call("click_feature", json!({"feature": top, "at": [10, 10, 20]}));
    a.field("f_hole_diameter", json!(6.6));
    a.field("f_hole_depth", json!(25));
    let t_hole = Instant::now();
    a.call("ok", json!({}));
    let hole_time = t_hole.elapsed();
    let hole = a.mesh("Hole.1");
    assert_eq!(hole["kind"], "texture_feature", "{hole}");
    assert_eq!(hole["acts_on"], "TPMS Fill.1");
    assert_eq!(hole["field"], true);
    assert_eq!(hole["watertight"], true, "{hole}");
    let drilled = hole["volume"].as_f64().unwrap();
    // The bore cuts the solid sleeve: about pi 3.3^2 20.
    let bore = std::f64::consts::PI * 3.3 * 3.3 * 20.0;
    assert!(
        ((filled - drilled) - bore).abs() < 0.15 * bore,
        "{} vs {bore}",
        filled - drilled
    );

    // 2 x 2: 60 along X, 30 along Y.
    a.run("rect_pattern");
    a.field("f_pat_reference1", json!("activate"));
    a.call("click_feature", json!({"feature": "yz plane"}));
    a.field("f_pat_instances1", json!(2));
    a.field("f_pat_spacing1", json!(60));
    a.field("f_pat_reference2", json!("activate"));
    a.call("click_feature", json!({"feature": "zx plane"}));
    a.field("f_pat_instances2", json!(2));
    a.field("f_pat_spacing2", json!(30));
    a.call("ok", json!({}));
    let bores = a.mesh("RectPattern.1");
    assert_eq!(bores["acts_on"], "Hole.1", "{bores}");
    let four = bores["volume"].as_f64().unwrap();
    assert!(
        ((filled - four) - 4.0 * bore).abs() < 0.15 * 4.0 * bore,
        "{}",
        filled - four
    );

    // A pocket 5 deep in the middle; a boss 4 high and its mirror.
    rectangle_on(&mut a, &top, [30.0, 15.0], [50.0, 35.0]);
    a.run("pocket");
    a.field("f_length", json!(5));
    a.call("ok", json!({}));
    let pocketed = a.mesh("Pocket.1");
    assert_eq!(pocketed["watertight"], true, "{pocketed}");
    rectangle_on(&mut a, &top, [20.0, 20.0], [26.0, 30.0]);
    a.run("pad");
    a.field("f_length", json!(4));
    a.call("ok", json!({}));
    let boss = last_row(&mut a);
    let middle = plane(&mut a, "yz plane", 40.0);
    a.call("click_empty", json!({}));
    a.call("click_feature", json!({"feature": boss}));
    a.run("part_mirror");
    a.call("click_feature", json!({"feature": middle}));
    let t_mirror = Instant::now();
    a.call("ok", json!({}));
    let mirror_time = t_mirror.elapsed();
    let part = a.mesh("Mirror.1");
    assert_eq!(part["watertight"], true, "{part}");
    assert_eq!(part["manifold"], true, "{part}");
    let bbox = &part["bbox"];
    assert!(bbox["max"][2].as_f64().unwrap() > 23.5, "{bbox}");
    let boss_volume = part["volume"].as_f64().unwrap() - pocketed["volume"].as_f64().unwrap();
    assert!(
        (boss_volume - 2.0 * 6.0 * 10.0 * 4.0).abs() < 0.15 * 480.0,
        "{boss_volume}"
    );

    // Converted at 0.1 mm and written as a watertight STL.
    a.call("click_empty", json!({}));
    a.run("gt_convert_mesh");
    a.field("f_gt_source", json!("clear"));
    a.call("click_feature", json!({"feature": "Mirror.1"}));
    a.field("f_gt_tolerance", json!(0.1));
    let t_conv = Instant::now();
    a.call("ok", json!({}));
    let conv_time = t_conv.elapsed();
    let conv = a.mesh("Mesh Conversion.1");
    assert_eq!(conv["watertight"], true, "{conv}");
    assert_eq!(conv["manifold"], true, "{conv}");
    let r = a.call(
        "export_file",
        json!({"format": "stl_binary", "body": "Mesh Conversion.1"}),
    );
    let note = r["notes"][0].as_str().unwrap();
    let stl = kangal_mcp::base64::decode(note.rsplit("base64: ").next().unwrap()).unwrap();
    assert!(watertight(&stl), "the exported STL is watertight");
    eprintln!(
        "mounting plate: fill {} tris {:.0} mm3 in {:?}; hole {:?}; mirror {} tris {:.0} mm3 in {:?}; \
         conversion {} tris {:.0} mm3 deviation {} in {:?}; all {:?}",
        fill["triangles"],
        filled,
        fill_time,
        hole_time,
        part["triangles"],
        part["volume"].as_f64().unwrap(),
        mirror_time,
        conv["triangles"],
        conv["volume"].as_f64().unwrap(),
        conv["deviation"],
        conv_time,
        t.elapsed()
    );
}

/// The I3b mounting plate built on its fill, through tool calls only: the
/// plate, the bolt body, the kept gyroid fill, a Hole and its 2 x 2
/// pattern, a pocket, a boss and its mirror. Ends with Mirror.1 last.
fn mounting_plate(a: &mut Agent) {
    a.run("sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.run("rectangle");
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("sketch_point", json!({"x": 80, "y": 50}));
    a.run("exit_sketch");
    a.run("pad");
    a.field("f_length", json!(20));
    a.call("ok", json!({}));
    a.call("click_empty", json!({}));
    a.run("insert_body");
    a.run("sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    for (x, y) in [(10, 10), (70, 10), (10, 40), (70, 40)] {
        a.run("circle");
        a.call("sketch_point", json!({"x": x, "y": y}));
        a.call("sketch_point", json!({"x": f64::from(x) + 3.3, "y": y}));
    }
    a.run("exit_sketch");
    a.run("pad");
    a.field("f_length", json!(20));
    a.call("ok", json!({}));
    a.call("click_empty", json!({}));
    a.run("gt_tpms_fill");
    a.field("f_gt_input", json!("clear"));
    a.call("click_feature", json!({"feature": "PartBody"}));
    a.field("f_gt_type", json!("Gyroid"));
    a.field("f_gt_cell", json!(10));
    a.field("f_gt_wall", json!(1));
    a.field("f_gt_skin", json!(1.5));
    a.field("f_gt_keep_out", json!("activate"));
    a.call("click_feature", json!({"feature": "Body.2"}));
    a.field("f_gt_sleeve", json!(2));
    a.call("ok", json!({}));
    a.call("click_feature", json!({"feature": "TPMS Fill.1"}));
    a.run("define_in_work_object");
    let top = plane(a, "xy plane", 20.0);
    a.call("click_empty", json!({}));
    a.run("hole");
    a.call("click_feature", json!({"feature": top, "at": [10, 10, 20]}));
    a.field("f_hole_diameter", json!(6.6));
    a.field("f_hole_depth", json!(25));
    a.call("ok", json!({}));
    a.run("rect_pattern");
    a.field("f_pat_reference1", json!("activate"));
    a.call("click_feature", json!({"feature": "yz plane"}));
    a.field("f_pat_instances1", json!(2));
    a.field("f_pat_spacing1", json!(60));
    a.field("f_pat_reference2", json!("activate"));
    a.call("click_feature", json!({"feature": "zx plane"}));
    a.field("f_pat_instances2", json!(2));
    a.field("f_pat_spacing2", json!(30));
    a.call("ok", json!({}));
    rectangle_on(a, &top, [30.0, 15.0], [50.0, 35.0]);
    a.run("pocket");
    a.field("f_length", json!(5));
    a.call("ok", json!({}));
    rectangle_on(a, &top, [20.0, 20.0], [26.0, 30.0]);
    a.run("pad");
    a.field("f_length", json!(4));
    a.call("ok", json!({}));
    let boss = last_row(a);
    let middle = plane(a, "yz plane", 40.0);
    a.call("click_empty", json!({}));
    a.call("click_feature", json!({"feature": boss}));
    a.run("part_mirror");
    a.call("click_feature", json!({"feature": middle}));
    a.call("ok", json!({}));
    assert_eq!(a.mesh("Mirror.1")["watertight"], true);
}

/// The tree row of feature `name` in get_state.
fn tree_row(a: &mut Agent, name: &str) -> Value {
    let state = a.state();
    state["tree"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap_or_else(|| panic!("no row {name}"))
        .clone()
}

/// The I3b mounting plate converted to a solid (I4 acceptance): its body
/// is `Body.3`. Returns the tree row of the conversion and the time the
/// dialog's OK took.
fn converted_plate(a: &mut Agent) -> (Value, std::time::Duration) {
    use std::time::Instant;
    mounting_plate(a);

    a.call("click_empty", json!({}));
    a.run("gt_convert_solid");
    a.call("click_feature", json!({"feature": "Mirror.1"}));
    a.field("f_gt_convert_solid_tolerance", json!(0.5));
    let t = Instant::now();
    a.call("ok", json!({}));
    let took = t.elapsed();
    let row = tree_row(a, "Solid Conversion.1");
    assert_eq!(row["source"], "Mirror.1", "{row}");
    assert_eq!(row["budget_held"], true, "{row}");
    assert!(row["deviation"].as_f64().unwrap() <= 0.5 + 1e-9, "{row}");

    // The four bores: exact cylinders of radius 3.3 along z.
    let bores = a.call(
        "find_subs",
        json!({"feature": "Body.3", "type": "cylinder", "radius": 3.3}),
    );
    assert!(bores["count"].as_u64().unwrap() >= 4, "{bores}");
    // The outer faces: exact planes at x = 0 and 80, y = 0 and 50, z = 0.
    for (normal, min, max) in [
        ([-1, 0, 0], [-1, -1, -1], [1, 51, 21]),
        ([1, 0, 0], [79, -1, -1], [81, 51, 21]),
        ([0, -1, 0], [-1, -1, -1], [81, 1, 21]),
        ([0, 1, 0], [-1, 49, -1], [81, 51, 21]),
        ([0, 0, -1], [-1, -1, -1], [81, 51, 1]),
    ] {
        let faces = a.call(
            "find_subs",
            json!({"feature": "Body.3", "type": "plane", "normal": normal,
                   "within": {"min": min, "max": max}}),
        );
        assert!(faces["count"].as_u64().unwrap() >= 1, "{normal:?}: {faces}");
    }

    (row, took)
}

/// I4 acceptance: the gyroid mounting plate converts to a solid whose bores
/// and outer faces are exact, and that exports as IGES solids. Open since
/// the fold fixing: the faceted deviation measures 0.58 against the
/// tolerance of 0.5, at vertices just above the pocket's floor where the
/// gyroid's walls stand on it (docs/design/implicit-core.md §15.4).
#[test]
#[ignore = "deviation 0.58 > 0.5: a faceted strip between two pieces collapses away (implicit-core.md 15.4)"]
fn an_agent_converts_the_gyroid_mounting_plate_to_a_solid() {
    let mut a = Agent::new();
    let (row, took) = converted_plate(&mut a);
    // Exported as IGES solids (B-rep objects).
    let r = a.call(
        "export_file",
        json!({"format": "iges_brep", "body": "Body.3"}),
    );
    let note = r["notes"][0].as_str().unwrap();
    let igs = kangal_mcp::base64::decode(note.rsplit("base64: ").next().unwrap()).unwrap();
    assert!(igs.len() > 1000);
    eprintln!(
        "mounting plate to solid: {} faces ({} exact {}, {} facets), deviation {}, \
         mesh {} triangles, conversion {} s (dialog OK {:?}), IGES {} bytes",
        row["faces"],
        row["exact_faces"],
        row["exact_by_type"],
        row["facets"],
        row["deviation"],
        row["mesh_triangles"],
        row["seconds"],
        took,
        igs.len()
    );
}

/// I4 acceptance, the fillet: open. The mesher's folds are mostly gone
/// (three left on the plate at the conversion's cell of 1 mm), but the
/// conversion now measures its faceted deviation at 0.58 against the
/// tolerance of 0.5 (docs/design/implicit-core.md §15).
#[test]
#[ignore = "conversion deviation 0.58 > 0.5 and three folds left (implicit-core.md 15)"]
fn a_converted_gyroid_mounting_plate_takes_a_fillet() {
    let mut a = Agent::new();
    converted_plate(&mut a);
    // A fillet of 1 on the top edge along y = 0.
    let edges = a.call(
        "find_subs",
        json!({"feature": "Body.3", "kind": "edge", "type": "line",
               "within": {"min": [-1, -1, 19], "max": [81, 1, 21]}}),
    );
    let edge = edges["matches"][0]["name"]
        .as_str()
        .expect("the top edge")
        .to_owned();
    a.call("click_empty", json!({}));
    a.run("edge_fillet");
    a.field("f_fillet_radius", json!(1));
    a.call("click_sub", json!({"name": edge}));
    a.call("ok", json!({}));
    let fillet = last_row(&mut a);
    let fillet_row = tree_row(&mut a, &fillet);
    assert!(fillet_row["error"].is_null(), "{fillet_row}");
    let rounds = a.call(
        "find_subs",
        json!({"feature": "Body.3", "type": "cylinder", "radius": 1}),
    );
    assert!(rounds["count"].as_u64().unwrap() >= 1, "{rounds}");
}

/// A graded gyroid lampshade through tool calls only: a tube 80 across
/// with a 4 mm wall, 160 high, filled with a gyroid whose cell grades from
/// 18 at the foot to 12 at the top and whose wall grades from 2.2 to 1.6,
/// with no skin (the light passes through). Ends with TPMS Fill.1.
fn graded_lamp(a: &mut Agent) {
    a.run("sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    for r in [40.0, 36.0] {
        a.run("circle");
        a.call("sketch_point", json!({"x": 0, "y": 0}));
        a.call("sketch_point", json!({"x": r, "y": 0}));
    }
    a.run("exit_sketch");
    a.run("pad");
    a.field("f_length", json!(160));
    a.call("ok", json!({}));
    a.call("click_empty", json!({}));
    a.run("gt_tpms_fill");
    a.field("f_gt_input", json!("clear"));
    a.call("click_feature", json!({"feature": "PartBody"}));
    a.field("f_gt_type", json!("Gyroid"));
    a.field("f_gt_cell", json!(18));
    a.field("f_gt_wall", json!(2.2));
    a.field("f_gt_skin", json!(0));
    a.field("f_gt_grade", json!(1));
    a.field("f_gt_wall_end", json!(1.6));
    a.field("f_gt_cell_grade", json!(1));
    a.field("f_gt_cell_end", json!(12));
    a.call("ok", json!({}));
    let fill = a.mesh("TPMS Fill.1");
    assert_eq!(fill["watertight"], true, "{fill}");
}

/// The bracket filled with an octet lattice of strut radius 1 in a 1.5 mm
/// skin. Ends with Lattice Fill.1.
fn lattice_bracket(a: &mut Agent) {
    bracket(a);
    a.run("gt_lattice_fill");
    a.field("f_gt_input", json!("clear"));
    a.call("click_feature", json!({"feature": "PartBody"}));
    a.field("f_gt_type", json!("Octet truss"));
    a.field("f_gt_cell", json!(8));
    a.field("f_gt_radius", json!(1.0));
    a.field("f_gt_skin", json!(1.5));
    a.call("ok", json!({}));
    assert_eq!(a.mesh("Lattice Fill.1")["watertight"], true);
}

/// The texture result `name`'s own result (its mesh, deviation and
/// topology for a conversion).
fn made_named(a: &Agent, name: &str) -> std::sync::Arc<kangal_core::implicit::Made> {
    let s = a.server.workspace.active().expect("a document");
    let id =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .id;
    kangal_core::implicit::made_of(&s.cx.build, id).expect("a texture result")
}

/// Converts `source` to a mesh at `tolerance` with the dialog and returns
/// the conversion's result and how long OK took.
fn mesh_conversion(
    a: &mut Agent,
    source: &str,
    tolerance: f64,
) -> (
    std::sync::Arc<kangal_core::implicit::Made>,
    std::time::Duration,
) {
    a.call("click_empty", json!({}));
    a.run("gt_convert_mesh");
    a.field("f_gt_source", json!("clear"));
    a.call("click_feature", json!({"feature": source}));
    a.field("f_gt_tolerance", json!(tolerance));
    let t = std::time::Instant::now();
    a.call("ok", json!({}));
    let took = t.elapsed();
    let row = last_row(a);
    (made_named(a, &row), took)
}

/// What a trial part's conversion must be: closed, a 2-manifold as
/// written, no folds, within its tolerance, its triangles and volume in a
/// band, and OK within a time ceiling (generous: a slow machine or a
/// debug build is not a failure, a pass gone quadratic is).
fn check_trial(
    what: &str,
    c: &kangal_core::implicit::Made,
    tolerance: f64,
    triangles: (usize, usize),
    volume: (f64, f64),
    took: std::time::Duration,
    ceiling: f64,
) {
    let mesh = &c.mesh;
    let folds = mesh.folds(kangal_mesh::FOLD_COS).len();
    eprintln!(
        "{what}: {} triangles, {:.0} mm3, deviation {}, folds {folds}, {:?}, OK {:?}",
        mesh.triangles.len(),
        mesh.volume(),
        c.deviation,
        c.topology,
        took
    );
    assert!(c.topology.is_watertight(), "{what}: {:?}", c.topology);
    assert!(c.topology.is_manifold(), "{what}: {:?}", c.topology);
    assert_eq!(folds, 0, "{what}: folds");
    assert!(
        c.deviation <= tolerance,
        "{what}: deviation {}",
        c.deviation
    );
    let n = mesh.triangles.len();
    assert!(
        n >= triangles.0 && n <= triangles.1,
        "{what}: {n} triangles"
    );
    let v = mesh.volume();
    assert!(v >= volume.0 && v <= volume.1, "{what}: volume {v}");
    assert!(took.as_secs_f64() < ceiling, "{what}: OK took {took:?}");
}

/// GT5 trial part: the bracket filled with a gyroid in a skin of 2,
/// converted at 0.1.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn trial_the_gyroid_bracket_converts_closed_and_unfolded() {
    let mut a = Agent::new();
    bracket(&mut a);
    a.run("gt_tpms_fill");
    a.field("f_gt_input", json!("clear"));
    a.call("click_feature", json!({"feature": "PartBody"}));
    a.field("f_gt_type", json!("Gyroid"));
    a.field("f_gt_cell", json!(10));
    a.field("f_gt_wall", json!(1));
    a.field("f_gt_skin", json!(2));
    a.call("ok", json!({}));
    let (c, took) = mesh_conversion(&mut a, "TPMS Fill.1", 0.1);
    check_trial(
        "gyroid bracket",
        &c,
        0.1,
        (1, usize::MAX),
        (1.0, f64::MAX),
        took,
        600.0,
    );
}

/// GT5 trial part: the bracket filled with an octet truss (struts meeting
/// at nodes: concave creases all round), converted at 0.2.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn trial_the_lattice_bracket_converts_closed_and_unfolded() {
    let mut a = Agent::new();
    lattice_bracket(&mut a);
    let (c, took) = mesh_conversion(&mut a, "Lattice Fill.1", 0.2);
    check_trial(
        "lattice bracket",
        &c,
        0.2,
        (1, usize::MAX),
        (1.0, f64::MAX),
        took,
        600.0,
    );
}

/// GT5 trial part: the graded gyroid lamp, converted at 0.3.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn trial_the_graded_lamp_converts_closed_and_unfolded() {
    let mut a = Agent::new();
    graded_lamp(&mut a);
    let (c, took) = mesh_conversion(&mut a, "TPMS Fill.1", 0.3);
    check_trial(
        "graded lamp",
        &c,
        0.3,
        (1, usize::MAX),
        (1.0, f64::MAX),
        took,
        600.0,
    );
}

/// GT5 trial part: the drilled, pocketed and mirrored mounting plate,
/// converted at 0.1 with no warning (GT1: the bores' rims once measured a
/// few per cent over the tolerance).
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn trial_the_mounting_plate_converts_closed_unfolded_and_within_tolerance() {
    let mut a = Agent::new();
    mounting_plate(&mut a);
    let (c, took) = mesh_conversion(&mut a, "Mirror.1", 0.1);
    let row = tree_row(&mut a, "Mesh Conversion.1");
    assert!(
        row["error"].is_null() && row["update_warning"].is_null(),
        "{row}"
    );
    // Measured: 3 696 872 triangles, 38 362 mm3, OK 105 s (test profile).
    check_trial(
        "mounting plate",
        &c,
        0.1,
        (3_300_000, 4_100_000),
        (37_000.0, 39_700.0),
        took,
        400.0,
    );
}
