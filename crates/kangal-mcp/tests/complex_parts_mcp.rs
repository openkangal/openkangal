// SPDX-License-Identifier: AGPL-3.0-or-later
//! The complex-part trial through the MCP tools (second
//! audit): the L-bracket and the flange built
//! by tool calls alone, the way an agent that reads only the tool
//! descriptions, get_state and list_subs would do it. Geometry is found from
//! list_subs (planes, edges by their end points, circles by centre and
//! radius) and sketch coordinates from get_state's sketch plane.

#[path = "../../kangal-commands/tests/support/complex.rs"]
mod complex;
#[path = "../../kangal-commands/tests/support/parts.rs"]
mod parts;

use kangal_mcp::Server;
use serde_json::{json, Value};

kangal_commands::install_for_tests!();

struct Agent {
    server: Server,
    next_id: i64,
    /// Every place where the tools or the state were not enough, for the
    /// audit report (printed at the end of each test).
    notes: Vec<String>,
}

impl Agent {
    fn new() -> Agent {
        let mut a = Agent {
            server: Server::new(),
            next_id: 0,
            notes: Vec::new(),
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

    fn ok(&mut self) -> Value {
        self.call("ok", json!({}))
    }

    fn state(&mut self) -> Value {
        self.call("get_state", json!({}))
    }

    fn subs(&mut self) -> Value {
        self.call("list_subs", json!({"feature": "PartBody"}))
    }

    /// The planar face with outward normal `n` whose plane holds `p`; the
    /// faces on one plane cannot be told apart from list_subs.
    fn plane_face(&mut self, n: [f64; 3], p: [f64; 3]) -> i64 {
        let subs = self.subs();
        let found: Vec<i64> = subs["faces"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["surface"]["type"] == "plane")
            .filter(|f| {
                let o = vec3(&f["surface"]["origin"]);
                let m = vec3(&f["surface"]["normal"]);
                near3(m, n) && dot(sub3(p, o), m).abs() < 1e-6
            })
            .map(|f| f["index"].as_i64().unwrap())
            .collect();
        if found.len() != 1 {
            self.notes.push(format!(
                "list_subs: {} planar faces with normal {n:?} through {p:?}; a face's extent (box, centre, area) is not given, so the agent cannot tell which one holds the point",
                found.len()
            ));
        }
        *found.first().expect("a face on that plane")
    }

    /// The straight edge from `a` to `b` (either way).
    fn line_edge(&mut self, a: [f64; 3], b: [f64; 3]) -> i64 {
        let subs = self.subs();
        subs["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| {
                let (s, t) = (vec3(&e["start"]), vec3(&e["end"]));
                e["curve"]["type"] == "line"
                    && ((near3(s, a) && near3(t, b)) || (near3(s, b) && near3(t, a)))
            })
            .unwrap_or_else(|| panic!("no edge {a:?} - {b:?}"))["index"]
            .as_i64()
            .unwrap()
    }

    /// The circular edge with this centre and radius (one of them if the
    /// circle is split in arcs).
    fn circle_edge(&mut self, c: [f64; 3], r: f64) -> i64 {
        let subs = self.subs();
        subs["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| {
                e["curve"]["type"] == "circle"
                    && near3(vec3(&e["curve"]["center"]), c)
                    && (e["curve"]["radius"].as_f64().unwrap() - r).abs() < 1e-6
            })
            .unwrap_or_else(|| panic!("no circle at {c:?} r {r}"))["index"]
            .as_i64()
            .unwrap()
    }

    fn cylinder_face(&mut self, r: f64) -> i64 {
        let subs = self.subs();
        subs["faces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| {
                f["surface"]["type"] == "cylinder"
                    && (f["surface"]["radius"].as_f64().unwrap() - r).abs() < 1e-6
            })
            .unwrap_or_else(|| panic!("no cylinder r {r}"))["index"]
            .as_i64()
            .unwrap()
    }

    fn click_face(&mut self, index: i64, at: Option<[f64; 3]>) -> Value {
        let mut args = json!({"feature": "PartBody", "kind": "face", "index": index});
        if let Some(p) = at {
            args["at"] = json!(p);
        }
        self.call("click_sub", args)
    }

    fn click_edge(&mut self, index: i64, additive: bool) -> Value {
        self.call(
            "click_sub",
            json!({"feature": "PartBody", "kind": "edge", "index": index, "additive": additive}),
        )
    }

    /// A model point in the coordinates of the sketch being edited.
    fn sketch_coords(&mut self, p: [f64; 3]) -> [f64; 2] {
        let st = self.state();
        let plane = &st["sketch"]["plane"];
        let (o, x, y) = (vec3(&plane["origin"]), vec3(&plane["x"]), vec3(&plane["y"]));
        let d = sub3(p, o);
        [dot(d, x), dot(d, y)]
    }

    fn point(&mut self, p: [f64; 2]) -> Value {
        self.call("sketch_point", json!({"x": p[0], "y": p[1]}))
    }

    /// A closed polygon with the Profile tool.
    fn polygon(&mut self, pts: &[[f64; 2]]) {
        self.run("profile");
        for p in pts {
            self.point(*p);
        }
        let r = self.point(pts[0]);
        assert!(r["active_command"].is_null(), "the profile closed: {r}");
    }

    fn sketch_elements(&mut self) -> Vec<Value> {
        self.state()["sketch"]["elements"]
            .as_array()
            .unwrap()
            .clone()
    }

    fn sketch_constraints(&mut self) -> Vec<Value> {
        self.state()["sketch"]["constraints"]
            .as_array()
            .unwrap()
            .clone()
    }

    /// The ids of elements that are new since `before`.
    fn new_elements(&mut self, before: usize) -> Vec<i64> {
        self.sketch_elements()[before..]
            .iter()
            .map(|e| e["id"].as_i64().unwrap())
            .collect()
    }

    fn volume(&mut self) -> f64 {
        let st = self.state();
        let solids = st["solids"].as_array().unwrap();
        assert_eq!(solids.len(), 1, "one solid: {solids:?}");
        assert!(
            st["tree"]
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["error"].is_null()),
            "no update error"
        );
        solids[0]["volume"].as_f64().unwrap()
    }

    fn report(&self, part: &str) {
        for n in &self.notes {
            eprintln!("[mcp note] {part}: {n}");
        }
    }
}

fn vec3(v: &Value) -> [f64; 3] {
    let a = v.as_array().unwrap_or_else(|| panic!("not a vector: {v}"));
    [0, 1, 2].map(|i| a[i].as_f64().unwrap())
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn near3(a: [f64; 3], b: [f64; 3]) -> bool {
    sub3(a, b).iter().all(|d| d.abs() < 1e-6)
}

fn rel_close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1.0)
}

// ---- 1. L-bracket ----------------------------------------------------------------

/// A counterbored hole on the horizontal leg's top, placed by two
/// dimensions in its positioning sketch to projected edges.
fn bracket_hole(a: &mut Agent, from_end: f64, from_side: f64) {
    let top = a.plane_face([0.0, 1.0, 0.0], [40.0, 8.0, 20.0]);
    a.run("hole");
    a.click_face(top, Some([80.0 - from_end - 1.3, 8.0, from_side + 0.7]));
    a.field("f_hole_type", json!("Counterbored"));
    a.field("f_hole_extension", json!("Up to last"));
    a.field("f_hole_diameter", json!(8));
    a.field("f_hole_head_diameter", json!(14));
    a.field("f_hole_head_depth", json!(3));
    let r = a.ok();
    let hole = r["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c.as_str())
        .find_map(|c| {
            c.strip_prefix("added feature Hole.")
                .map(|n| format!("Hole.{}", n.split(':').next().unwrap()))
        })
        .expect("a hole was added");
    a.call("activate", json!({"feature": hole}));
    a.field("f_hole_sketch", json!("press"));
    let st = a.state();
    assert_eq!(st["workbench"], "sketcher", "the positioning sketch opens");
    assert_eq!(st["parked_command"]["id"], "hole", "the dialog waits");
    assert!(
        st["dialog"].is_null(),
        "no dialog while the sketch is edited"
    );
    let point = st["sketch"]["elements"][0]["id"].as_i64().unwrap();
    // Project the end edge (x = 80) and the side edge (z = 0) of the face.
    let end = a.line_edge([80.0, 8.0, 0.0], [80.0, 8.0, 40.0]);
    let side_edges: Vec<i64> = {
        // The top face's edge on z = 0 runs from x = 8 to x = 80.
        vec![a.line_edge([8.0, 8.0, 0.0], [80.0, 8.0, 0.0])]
    };
    let before = a.sketch_elements().len();
    a.run("project_3d");
    a.click_edge(end, true);
    a.click_edge(side_edges[0], true);
    a.ok();
    let projected = a.new_elements(before);
    assert_eq!(projected.len(), 2);
    for (line, value) in [(projected[0], from_end), (projected[1], from_side)] {
        let n = a.sketch_constraints().len();
        a.run("constraint");
        a.call("click_point", json!({"part": "start", "element": point}));
        let r = a.call("click_element", json!({"element": line}));
        if !r["active_command"].is_null() {
            a.notes.push(
                "constraint between a point and a line waits for a placement click (sketch_point)"
                    .into(),
            );
            a.point([1.0, 1.0]);
        }
        let cs = a.sketch_constraints();
        assert_eq!(cs.len(), n + 1, "one dimension");
        let id = cs[n]["id"].as_i64().unwrap();
        a.call("edit_constraint", json!({"constraint": id}));
        a.field("f_value", json!(value));
        a.ok();
    }
    a.run("exit_sketch");
    let st = a.state();
    assert_eq!(
        st["active_command"]["id"], "hole",
        "the Hole dialog is back"
    );
    assert!(st["parked_command"].is_null());
    a.ok();
}

#[test]
fn bracket_through_mcp() {
    let mut a = Agent::new();
    a.run("sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.polygon(&[
        [0.0, 0.0],
        [80.0, 0.0],
        [80.0, 8.0],
        [8.0, 8.0],
        [8.0, 60.0],
        [0.0, 60.0],
    ]);
    a.run("exit_sketch");
    a.run("pad");
    a.field("f_length", json!(40));
    a.ok();
    assert!(rel_close(a.volume(), complex::BRACKET_L, 1e-9));

    bracket_hole(&mut a, 50.0, 20.0);
    bracket_hole(&mut a, 20.0, 20.0);
    assert!(rel_close(
        a.volume(),
        complex::BRACKET_L - 2.0 * complex::BRACKET_HOLE,
        1e-6
    ));

    // The slot on the outer face x = 0.
    let outer = a.plane_face([-1.0, 0.0, 0.0], [0.0, 30.0, 20.0]);
    a.run("sketch");
    a.click_face(outer, None);
    let (p, q) = (
        a.sketch_coords([0.0, 35.0, 12.0]),
        a.sketch_coords([0.0, 35.0, 28.0]),
    );
    a.run("elongated_hole");
    a.point(p);
    a.point(q);
    let r = a.call("set_value_field", json!({"key": "lf_radius", "value": 4}));
    assert!(r["active_command"].is_null(), "the slot is drawn: {r}");
    a.run("exit_sketch");
    a.run("pocket");
    a.field("f_type", json!("Up to last"));
    a.ok();

    // The rib on z = 0, on projected inner edges.
    let side = a.plane_face([0.0, 0.0, -1.0], [4.0, 30.0, 0.0]);
    a.run("sketch");
    a.click_face(side, None);
    let e1 = a.line_edge([8.0, 8.0, 0.0], [80.0, 8.0, 0.0]);
    let e2 = a.line_edge([8.0, 8.0, 0.0], [8.0, 60.0, 0.0]);
    let before = a.sketch_elements().len();
    a.run("project_3d");
    a.click_edge(e1, true);
    a.click_edge(e2, true);
    a.ok();
    for e in a.new_elements(before) {
        a.call("click_element", json!({"element": e}));
        a.run("element_toggle");
        a.call("click_empty", json!({}));
    }
    let pts = [[8.0, 8.0, 0.0], [40.0, 8.0, 0.0], [8.0, 40.0, 0.0]].map(|p| a.sketch_coords(p));
    a.polygon(&pts);
    a.run("exit_sketch");
    a.run("pad");
    a.field("f_length", json!(6));
    a.field("f_reversed", json!(true));
    a.ok();
    // After the rib, the face z = 0 under the rib: is it one face with the
    // L's side, or a face of its own on the same plane?
    a.plane_face([0.0, 0.0, -1.0], [20.0, 20.0, 0.0]);

    // Fillet of the inner corner above the rib, chamfers of two outer edges.
    let corner = a.line_edge([8.0, 8.0, 6.0], [8.0, 8.0, 40.0]);
    a.call("click_empty", json!({}));
    a.click_edge(corner, false);
    a.run("edge_fillet");
    a.field("f_fillet_radius", json!(5));
    a.ok();
    let c1 = a.line_edge([80.0, 8.0, 0.0], [80.0, 8.0, 40.0]);
    let c2 = a.line_edge([0.0, 60.0, 0.0], [0.0, 60.0, 40.0]);
    a.call("click_empty", json!({}));
    a.click_edge(c1, false);
    a.click_edge(c2, true);
    a.run("edge_chamfer");
    a.field("f_chamfer_length1", json!(2));
    a.ok();

    let v = a.volume();
    a.report("bracket");
    assert!(
        rel_close(v, complex::bracket_volume(), 1e-6),
        "{v} vs {}",
        complex::bracket_volume()
    );
    // The agent's journal replays to the same part in a new document.
    let journal = a.call("get_journal", json!({}));
    let text = journal
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| journal.to_string());
    a.call("new_document", json!({}));
    a.call("run_journal", json!({"text": text}));
    let v2 = a.volume();
    assert!(rel_close(v2, v, 1e-9), "replayed {v2} vs {v}");
}

// ---- 2. Flange -------------------------------------------------------------------

#[test]
fn flange_through_mcp() {
    let mut a = Agent::new();
    a.run("sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.polygon(&[
        [10.0, 0.0],
        [60.0, 0.0],
        [60.0, 12.0],
        [25.0, 12.0],
        [25.0, 40.0],
        [10.0, 40.0],
    ]);
    a.run("axis");
    a.point([0.0, -10.0]);
    a.point([0.0, 50.0]);
    a.run("exit_sketch");
    a.run("shaft");
    a.ok();
    assert!(rel_close(a.volume(), complex::FLANGE_SHAFT, 1e-9));

    let top = a.plane_face([0.0, 1.0, 0.0], [45.0, 12.0, 0.0]);
    a.run("hole");
    a.click_face(top, Some([45.0, 12.0, 0.0]));
    a.field("f_hole_extension", json!("Up to last"));
    a.field("f_hole_diameter", json!(9));
    a.ok();
    let hub = a.cylinder_face(25.0);
    a.run("circ_pattern");
    // The hole made last is selected: it is the object.
    a.field("f_cp_mode", json!("Complete crown"));
    a.field("f_cp_instances", json!(6));
    a.field("f_cp_axis", json!("activate"));
    a.click_face(hub, None);
    let st = a.state();
    let objects = st["dialog"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["key"] == "f_pat_objects")
        .cloned();
    eprintln!("pattern objects row: {objects:?}");
    a.ok();
    assert!(rel_close(
        a.volume(),
        complex::FLANGE_SHAFT - 6.0 * complex::FLANGE_HOLE,
        1e-6
    ));
    // T19-b: the tree row shows the angles the mode derives (complete
    // crown of 6: 60 deg apart, 360 in all), as the parameters do, not
    // the last values typed for another mode.
    let st = a.state();
    let row = st["tree"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "CircPattern.1")
        .cloned()
        .unwrap();
    assert!(
        (row["angle"].as_f64().unwrap() - 60.0).abs() < 1e-9,
        "{row}"
    );
    assert!(
        (row["total"].as_f64().unwrap() - 360.0).abs() < 1e-9,
        "{row}"
    );

    a.run("sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.run("rectangle");
    a.point([22.0, 25.0]);
    a.point([27.0, 29.0]);
    a.run("axis");
    a.point([0.0, -10.0]);
    a.point([0.0, 50.0]);
    a.run("exit_sketch");
    a.run("groove");
    a.ok();

    let step = a.circle_edge([0.0, 12.0, 0.0], 25.0);
    a.call("click_empty", json!({}));
    a.click_edge(step, false);
    a.run("edge_fillet");
    a.field("f_fillet_radius", json!(3));
    a.ok();
    let bore = a.circle_edge([0.0, 40.0, 0.0], 10.0);
    a.call("click_empty", json!({}));
    a.click_edge(bore, false);
    a.run("edge_chamfer");
    a.field("f_chamfer_length1", json!(1));
    a.ok();
    let v = a.volume();
    a.report("flange");
    assert!(
        rel_close(v, complex::flange_volume(), 1e-6),
        "{v} vs {}",
        complex::flange_volume()
    );

    // T14-m: list_subs gives every face an area without integrating the
    // curved ones numerically (seconds each on a B-spline or torus face):
    // exact where one pass is exact, else from the display triangles,
    // marked. Together they still make the solid's surface area.
    let subs = a.call("list_subs", json!({"feature": "PartBody"}));
    let faces = subs["faces"].as_array().unwrap();
    let total: f64 = faces.iter().map(|f| f["area"].as_f64().unwrap()).sum();
    let exact = a.state()["solids"][0]["surface_area"].as_f64().unwrap();
    assert!(rel_close(total, exact, 1e-2), "{total} vs {exact}");
    for f in faces {
        let planar = f["surface"]["type"] == "plane";
        assert!(
            !(planar && f.get("area_approximate").is_some()),
            "a planar face is exact: {f}"
        );
    }
}

/// F-04 (fixed in X1): list_subs gave a planar face by its plane only. The
/// two counterbore shoulders of the bracket's holes lie on one plane
/// (y = 5): each now has a box around its own hole, an area, and an inside
/// point on the face (an annulus: not in its hole) that click_sub accepts.
#[test]
fn list_subs_tells_coplanar_faces_apart() {
    let mut a = Agent::new();
    a.run("sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.polygon(&[
        [0.0, 0.0],
        [80.0, 0.0],
        [80.0, 8.0],
        [8.0, 8.0],
        [8.0, 60.0],
        [0.0, 60.0],
    ]);
    a.run("exit_sketch");
    a.run("pad");
    a.field("f_length", json!(40));
    a.ok();
    bracket_hole(&mut a, 50.0, 20.0);
    bracket_hole(&mut a, 20.0, 20.0);
    let subs = a.subs();
    let shoulders: Vec<&Value> = subs["faces"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| {
            f["surface"]["type"] == "plane"
                && near3(vec3(&f["surface"]["normal"]), [0.0, 1.0, 0.0])
                && (vec3(&f["surface"]["origin"])[1] - 5.0).abs() < 1e-6
        })
        .collect();
    assert_eq!(shoulders.len(), 2, "two shoulders on y = 5");
    assert!(
        shoulders
            .iter()
            .all(|f| !f["box"].is_null() || !f["center"].is_null()),
        "each face says where it is: {shoulders:?}"
    );
    // The shoulders of the counterbores (rings from the bore r 4 out to the
    // counterbore wall) at x 30 and x 60, z 20: each box is around its hole.
    let mut centres: Vec<f64> = Vec::new();
    for f in &shoulders {
        let (lo, hi) = (vec3(&f["box"]["min"]), vec3(&f["box"]["max"]));
        let c = [
            (lo[0] + hi[0]) / 2.0,
            (lo[1] + hi[1]) / 2.0,
            (lo[2] + hi[2]) / 2.0,
        ];
        assert!(
            (c[2] - 20.0).abs() < 0.2 && (c[1] - 5.0).abs() < 1e-9,
            "{f}"
        );
        centres.push(c[0]);
        let area = f["area"].as_f64().expect("an area");
        assert!(area > 0.0, "{f}");
        // The inside point is on the face (y = 5), inside its box, and in
        // the ring between the hole and the counterbore wall.
        let p = vec3(&f["inside"]);
        assert!((p[1] - 5.0).abs() < 1e-9, "{f}");
        for k in 0..3 {
            assert!(p[k] >= lo[k] - 1e-9 && p[k] <= hi[k] + 1e-9, "{f}");
        }
        let r = ((p[0] - c[0]).powi(2) + (p[2] - c[2]).powi(2)).sqrt();
        assert!(r > 4.0 + 1e-6, "not in the hole: r {r} ({f})");
        // click_sub takes it.
        let index = f["index"].as_i64().unwrap();
        a.call("click_empty", json!({}));
        a.click_face(index, Some(p));
    }
    centres.sort_by(f64::total_cmp);
    assert!(
        (centres[0] - 30.0).abs() < 0.2 && (centres[1] - 60.0).abs() < 0.2,
        "{centres:?}"
    );
    // Cylinders say how far they run along their axis: the bore r 4.
    let bore = subs["faces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["surface"]["type"] == "cylinder" && f["surface"]["radius"] == json!(4.0))
        .expect("a bore");
    let range = bore["axial_range"].as_array().expect("an axial range");
    let len = (range[1].as_f64().unwrap() - range[0].as_f64().unwrap()).abs();
    assert!(len > 1.0 && len <= 8.0 + 1e-9, "{bore}");
}

/// F-02 through MCP: the plate (built in the server's document with the
/// trial's code), its pocket sketch given a point on its circle at a
/// distance from the plate's edge; an agent edits that distance with
/// `set_parameter` (outside the Sketcher) out of the circle's reach:
/// get_state shows the update error on the sketch with the conflicting
/// constraints, by the names `sketch.constraints` uses, and the update stops
/// there (CF-34): the pocket is not updated.
#[test]
fn a_dimension_edited_through_mcp_against_another_is_an_update_error() {
    let mut a = Agent::new();
    let (sketch, second) = {
        let s: &mut kangal_core::session::Session = &mut a.server.workspace;
        let p = complex::plate(s);
        let c = complex::plate_second_radius(s, &p);
        let r = kangal_core::params::ParamRef::feature(
            c.sketch,
            kangal_core::params::fields::dimension_path(c.second),
        );
        (
            s.cx.doc.feature(c.sketch).unwrap().name.clone(),
            s.cx.doc.param_label(&r),
        )
    };
    assert!(a.state()["failed_features"].as_array().unwrap().is_empty());
    a.call(
        "set_parameter",
        json!({"parameter": second, "value": complex::CONFLICT_OUT_OF_REACH}),
    );
    let state = a.state();
    let row = state["tree"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == sketch.as_str())
        .unwrap()
        .clone();
    let error = row["update_error"].as_str().expect("an update error");
    assert!(error.contains("inconsistent"), "{error}");
    let conflicting: Vec<&str> = row["unsolved"]["conflicting"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(
        conflicting.iter().any(|c| c.starts_with("Radius.")),
        "{row}"
    );
    for c in &conflicting {
        assert!(error.contains(c), "{error}");
    }
    let failed = state["failed_features"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert_eq!(failed[0]["feature"], sketch.as_str(), "{failed:?}");
    let waiting = state["not_updated_features"].as_array().unwrap();
    assert!(
        waiting
            .iter()
            .any(|f| f.as_str().unwrap().starts_with("Pocket.")),
        "{waiting:?}"
    );
    let pocket = state["tree"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"].as_str().is_some_and(|n| n.starts_with("Pocket.")))
        .unwrap();
    assert_eq!(pocket["not_updated"], true, "{pocket}");
    // Back in reach: mended.
    a.call(
        "set_parameter",
        json!({"parameter": second, "value": complex::CONFLICT_DISTANCE}),
    );
    assert!(a.state()["failed_features"].as_array().unwrap().is_empty());
    assert!(a.state()["not_updated_features"]
        .as_array()
        .unwrap()
        .is_empty());
}

/// F-09 (fixed in X1): one point shape. Every tool takes a point as an
/// array (`[x, y]` in the sketch, `[x, y, z]` in the model), the shape
/// get_state and list_subs write; the objects `{x, y}` / `{x, y, z}` and
/// the separate `x`, `y` numbers of the older tools still work.
#[test]
fn every_tool_takes_a_point_in_one_shape() {
    let mut a = Agent::new();
    a.run("sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    // A rectangle by Profile, points in all three shapes.
    a.run("profile");
    a.call("sketch_point", json!({"at": [0, 0]}));
    a.call("sketch_point", json!({"at": {"x": 40, "y": 0}}));
    a.call("sketch_point", json!({"x": 40, "y": 20}));
    a.call("sketch_hover", json!({"at": [0, 20]}));
    a.call("sketch_point", json!({"at": [0, 20]}));
    let r = a.call("sketch_point", json!({"at": [0, 0]}));
    assert!(r["active_command"].is_null(), "closed: {r}");
    let elements = a.sketch_elements();
    assert_eq!(elements.len(), 4);
    // The state writes points as arrays: a line's ends.
    assert_eq!(elements[0]["start"], json!([0.0, 0.0]), "{}", elements[0]);
    // drag with 'to': the top right corner up by 5 (end of the second line).
    let second = elements[1]["id"].as_i64().unwrap();
    a.call(
        "drag",
        json!({"targets": [{"element": second, "part": "end", "to": [40, 25]}], "steps": 2}),
    );
    let moved = a.sketch_elements();
    let ends: Vec<[f64; 2]> = moved
        .iter()
        .flat_map(|e| ["start", "end"].map(|k| e[k].clone()))
        .map(|v| [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()])
        .collect();
    assert!(
        ends.iter()
            .any(|p| (p[0] - 40.0).abs() < 1e-6 && (p[1] - 25.0).abs() < 1e-6),
        "{moved:?}"
    );
    // A bad point says the shape.
    let e = a
        .try_call("sketch_hover", json!({"at": [1, 2, 3]}))
        .unwrap_err();
    assert!(e.contains("[x, y]"), "{e}");
    a.run("exit_sketch");
    a.run("pad");
    a.field("f_length", json!(10));
    a.ok();
    // click_sub 'at' as an array or an object: the top face, at its inside
    // point from list_subs.
    let subs = a.subs();
    let top = subs["faces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| {
            f["surface"]["type"] == "plane" && near3(vec3(&f["surface"]["normal"]), [0.0, 0.0, 1.0])
        })
        .unwrap()
        .clone();
    let p = vec3(&top["inside"]);
    let index = top["index"].as_i64().unwrap();
    a.click_face(index, Some(p));
    a.call("click_empty", json!({}));
    a.call(
        "click_sub",
        json!({"feature": "PartBody", "kind": "face", "index": index, "at": {"x": p[0], "y": p[1], "z": p[2]}}),
    );
    let selection = a.state()["selection"].clone();
    assert_eq!(selection.as_array().map(Vec::len), Some(1), "{selection}");
}
