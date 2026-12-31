// SPDX-License-Identifier: AGPL-3.0-or-later
//! The AI-ready package A of the agent interface: geometric queries
//! (`find_subs`), structured results with an output schema on every tool,
//! names of faces in every form, short selection replies and numeric volume
//! changes (docs/design/mcp.md).

use kangal_mcp::Server;
use serde_json::{json, Value};

kangal_commands::install_for_tests!();

struct Agent {
    server: Server,
    next_id: i64,
}

/// A tool result: the text parsed as JSON when it is JSON, and isError.
struct Reply {
    value: Value,
    text: String,
    is_error: bool,
}

impl Agent {
    fn new() -> Agent {
        Agent::with(Server::new())
    }

    fn with(server: Server) -> Agent {
        let mut a = Agent { server, next_id: 0 };
        a.server.handler.list_all();
        let r = a.rpc("initialize", json!({"protocolVersion": "2025-06-18"}));
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        a
    }

    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let msg = json!({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params});
        serde_json::from_str(&self.server.handle(&msg.to_string()).unwrap()).unwrap()
    }

    /// The whole result of a tool call: content, structuredContent, isError.
    fn result(&mut self, name: &str, args: Value) -> Value {
        let r = self.rpc("tools/call", json!({"name": name, "arguments": args}));
        assert!(r["error"].is_null(), "{name}: protocol error {r}");
        r["result"].clone()
    }

    fn try_call(&mut self, name: &str, args: Value) -> Reply {
        let result = self.result(name, args);
        let text = result["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        Reply {
            value: serde_json::from_str(&text).unwrap_or(Value::Null),
            text,
            is_error: result["isError"].as_bool().unwrap(),
        }
    }

    fn call(&mut self, name: &str, args: Value) -> Value {
        let r = self.try_call(name, args.clone());
        assert!(!r.is_error, "{name} {args} failed: {}", r.text);
        r.value
    }

    fn volume(&mut self) -> f64 {
        self.call("get_state", json!({}))["solids"][0]["volume"]
            .as_f64()
            .unwrap()
    }
}

/// A sketch on the xy plane or on a face, drawn with tools and points.
fn sketch(a: &mut Agent, on: Value, draw: &[(&str, [f64; 2])]) {
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "sketch"}));
    let r = match on.get("name") {
        Some(_) => a.call("click_sub", on),
        None => a.call("click_feature", on),
    };
    assert_eq!(r["workbench"], "sketcher", "{r}");
    for (tool, p) in draw {
        if !tool.is_empty() {
            a.call("run_command", json!({"command": tool}));
        }
        a.call("sketch_point", json!({"at": p}));
    }
    a.call("run_command", json!({"command": "exit_sketch"}));
}

/// A plate 40 x 20 x 20 (Pad.1) with a 10 x 10 pocket 5 deep (Pocket.1)
/// and a through hole of radius 4 at (30, 10) (Pocket.2).
fn plate(a: &mut Agent) {
    sketch(
        a,
        json!({"feature": "xy plane"}),
        &[("rectangle", [0.0, 0.0]), ("", [40.0, 20.0])],
    );
    a.call("run_command", json!({"command": "pad"}));
    a.call("ok", json!({}));
    let top = json!({"feature": "Pad.1", "name": "Face(Pad.1:EndCap.1)"});
    sketch(
        a,
        top.clone(),
        &[("rectangle", [5.0, 5.0]), ("", [15.0, 15.0])],
    );
    a.call("run_command", json!({"command": "pocket"}));
    a.call("set_field", json!({"key": "f_length", "value": 5}));
    a.call("ok", json!({}));
    sketch(a, top, &[("circle", [30.0, 10.0]), ("", [34.0, 10.0])]);
    a.call("run_command", json!({"command": "pocket"}));
    a.call("set_field", json!({"key": "f_type", "value": "Up to last"}));
    a.call("ok", json!({}));
    a.call("click_empty", json!({}));
}

fn names(r: &Value) -> Vec<String> {
    r["matches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn find_subs_filters_the_faces_and_edges_of_a_plate_by_geometry() {
    let mut a = Agent::new();
    plate(&mut a);
    // Planar faces looking up: the top and the pocket floor.
    let up = a.call("find_subs", json!({"kind": "face", "normal": [0, 0, 1]}));
    assert_eq!(up["feature"], "PartBody");
    let mut found = names(&up);
    found.sort();
    assert_eq!(found, ["Face(Pad.1:EndCap.1)", "Face(Pocket.1:EndCap.1)"]);
    // Only the top, by where its centre is.
    let top = a.call(
        "find_subs",
        json!({"normal": [0, 0, 1], "within": {"min": [-1, -1, 19], "max": [41, 21, 21]}}),
    );
    assert_eq!(top["count"], 1, "{top}");
    let row = &top["matches"][0];
    assert_eq!(row["kind"], "face");
    assert_eq!(row["label"], "Pad.1\\EndCap.1");
    assert_eq!(row["made_by"], "Pad.1");
    assert_eq!(row["surface"]["type"], "plane");
    // 800 less the pocket's 100 and the hole's 16 pi.
    let area = 800.0 - 100.0 - 16.0 * std::f64::consts::PI;
    assert!((row["area"].as_f64().unwrap() - area).abs() < 1e-6, "{row}");
    assert!(
        row["description"]
            .as_str()
            .unwrap()
            .starts_with("plane, normal (0, 0, 1)"),
        "{row}"
    );
    // The hole by type and radius: concave, along z.
    let hole = a.call("find_subs", json!({"type": "cylinder", "radius": 4}));
    assert_eq!(names(&hole), ["Face(Pocket.2:Side.1)"], "{hole}");
    let hole_row = &hole["matches"][0];
    assert_eq!(hole_row["surface"]["axis"], json!([0.0, 0.0, 1.0]));
    assert!(hole_row["description"]
        .as_str()
        .unwrap()
        .contains("concave"));
    assert_eq!(
        a.call("find_subs", json!({"type": "cylinder", "radius_min": 4.5}))["count"],
        0
    );
    // The edge between the top and the hole: a circle of radius 4 at z = 20.
    let rim = a.call(
        "find_subs",
        json!({"between": ["Face(Pad.1:EndCap.1)", "Face(Pocket.2:Side.1)"]}),
    );
    assert!(rim["count"].as_u64().unwrap() >= 1, "{rim}");
    for e in rim["matches"].as_array().unwrap() {
        assert_eq!(e["kind"], "edge");
        assert_eq!(e["curve"]["type"], "circle");
        assert_eq!(e["curve"]["radius"], 4.0);
        assert_eq!(e["middle"][2], 20.0, "{e}");
    }
    // The faces around the pocket floor: its four walls.
    let walls = a.call(
        "find_subs",
        json!({"adjacent_to": "Face(Pocket.1:EndCap.1)"}),
    );
    assert_eq!(walls["count"], 4, "{walls}");
    for w in walls["matches"].as_array().unwrap() {
        assert!(
            w["name"]
                .as_str()
                .unwrap()
                .starts_with("Face(Pocket.1:Side."),
            "{w}"
        );
    }
    // The edges of the floor: four lines of 10 mm.
    let floor = a.call("find_subs", json!({"of_face": "Face(Pocket.1:EndCap.1)"}));
    assert_eq!(floor["count"], 4);
    for e in floor["matches"].as_array().unwrap() {
        assert_eq!(e["length"], 10.0, "{e}");
    }
    // Its corners.
    let corners = a.call(
        "find_subs",
        json!({"of_face": "Face(Pocket.1:EndCap.1)", "kind": "vertex"}),
    );
    assert_eq!(corners["count"], 4);
    // What Pocket.1 made: four walls and the floor.
    let made = a.call("find_subs", json!({"kind": "face", "made_by": "Pocket.1"}));
    assert_eq!(made["count"], 5);
    // The vertical edge nearest a point on the origin's edge.
    let near = a.call(
        "find_subs",
        json!({"kind": "edge", "axis": [0, 0, -1], "near": [0, 0, 10], "limit": 1}),
    );
    assert_eq!(near["matches"].as_array().unwrap().len(), 1);
    assert!(near["count"].as_u64().unwrap() > 4, "{near}");
    let edge = &near["matches"][0];
    assert_eq!(edge["distance"], 0.0);
    assert_eq!(edge["length"], 20.0);
    assert_eq!(edge["curve"]["type"], "line");
    // A wrong filter says what is valid.
    let bad = a.try_call("find_subs", json!({"type": "nurbs"}));
    assert!(
        bad.is_error && bad.text.contains("cylinder"),
        "{}",
        bad.text
    );
    // The match can be clicked by its name.
    a.call("run_command", json!({"command": "edge_fillet"}));
    let name = edge["name"].as_str().unwrap();
    a.call("click_sub", json!({"feature": "Pad.1", "name": name}));
    a.call("set_field", json!({"key": "f_fillet_radius", "value": 2}));
    let before = a.volume();
    a.call("ok", json!({}));
    let removed = 4.0 * (1.0 - std::f64::consts::PI / 4.0) * 20.0;
    assert!((before - a.volume() - removed).abs() < 1e-6);
    // The fillet is a convex cylinder of radius 2.
    let round = a.call("find_subs", json!({"type": "cylinder", "radius": 2}));
    assert_eq!(round["count"], 1);
    assert!(round["matches"][0]["description"]
        .as_str()
        .unwrap()
        .contains("convex"));
}

/// A value of the first type a schema property allows, for a call that only
/// has to get past the argument check.
fn dummy(prop: &Value) -> Value {
    let ty = match &prop["type"] {
        Value::Array(types) => types[0].as_str().unwrap_or("string").to_owned(),
        Value::String(t) => t.clone(),
        _ => "string".to_owned(),
    };
    match ty.as_str() {
        "integer" | "number" => json!(1),
        "boolean" => json!(false),
        "array" => json!([0, 0]),
        "object" => json!({}),
        _ => json!("x"),
    }
}

#[test]
fn every_tool_declares_an_output_schema_and_its_structured_content_meets_it() {
    use kangal_core::recovery::MemoryRecoveryStore;
    use std::collections::{BTreeMap, BTreeSet};
    let store = MemoryRecoveryStore::default();
    // An earlier run leaves a recovery record to list and discard.
    let mut first = Agent::with(Server::new().with_recovery(Box::new(store.clone())));
    plate(&mut first);
    let mut a = Agent::with(Server::new().with_recovery(Box::new(store.clone())));
    let tools = a.rpc("tools/list", json!({}))["result"]["tools"].clone();
    let mut schemas = BTreeMap::new();
    for t in tools.as_array().unwrap() {
        let name = t["name"].as_str().unwrap().to_owned();
        let schema = t["outputSchema"].clone();
        assert_eq!(
            schema["type"], "object",
            "{name}: the root of an output schema is an object"
        );
        schemas.insert(name, (schema, t["inputSchema"].clone()));
    }
    let covered = std::cell::RefCell::new(BTreeSet::new());
    let check = |a: &mut Agent, name: &str, args: Value| {
        let result = a.result(name, args.clone());
        let text = result["content"][0]["text"].as_str().unwrap_or_default();
        let Some(structured) = result.get("structuredContent") else {
            assert!(
                result["isError"] == true && serde_json::from_str::<Value>(text).is_err(),
                "{name} {args}: no structuredContent in {result}"
            );
            return;
        };
        if let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(text) {
            if structured.get("media_type").is_none() {
                assert_eq!(
                    &v, structured,
                    "{name}: the structured content is the text's JSON"
                );
            }
        }
        let (schema, _) = &schemas[name];
        if let Err(e) = kangal_mcp::output::validate(structured, schema) {
            panic!("{name} {args}: {e}\n{structured}");
        }
        covered.borrow_mut().insert(name.to_owned());
    };
    let records = a.call("list_recovery", json!({}));
    check(&mut a, "list_recovery", json!({}));
    let key = records["records"][0]["key"].as_str().unwrap().to_owned();
    check(&mut a, "answer_recovery", json!({"answer": "later"}));
    check(&mut a, "discard_recovery", json!({"key": key}));
    check(&mut a, "recover_document", json!({"key": "none"}));
    plate(&mut a);
    let explicit: Vec<(&str, Value)> = vec![
        ("abilities", json!({})),
        ("abilities", json!({"at": "pad"})),
        ("tool_sets", json!({})),
        ("tool_sets", json!({"on": "sketch"})),
        ("call_tool", json!({"tool": "list_documents"})),
        ("list_documents", json!({})),
        ("get_state", json!({})),
        ("list_commands", json!({})),
        ("list_commands", json!({"query": "fillet"})),
        (
            "list_commands",
            json!({"workbench": "sketcher", "full": true}),
        ),
        ("list_subs", json!({"feature": "PartBody"})),
        ("find_subs", json!({"type": "cylinder"})),
        (
            "find_subs",
            json!({"kind": "vertex", "near": [0, 0, 0], "limit": 2}),
        ),
        ("get_document_text", json!({})),
        ("get_format_spec", json!({})),
        ("get_format_spec", json!({"part": "schema"})),
        ("get_journal", json!({})),
        ("render", json!({"size": 64})),
        ("render_shaded", json!({"size": 64})),
        ("pick_point", json!({"size": 64, "x": 32, "y": 32})),
        ("get_tool_help", json!({})),
        ("get_tool_help", json!({"command": "pad"})),
        ("get_tool_help", json!({"section": "pads"})),
        ("set_ribbon_pin", json!({"command": "pad", "reset": true})),
        ("set_toolbar_layout", json!({"reset": true})),
        ("interface_settings", json!({})),
        ("customize_layout", json!({})),
        ("set_ribbon_visibility", json!({"reset": true})),
        ("get_settings", json!({"query": "unit"})),
        (
            "set_setting",
            json!({"setting": "undo_steps", "value": 100}),
        ),
        ("set_setting", json!({"setting": "undo_steps"})),
        ("export_settings", json!({})),
        ("export_shortcuts", json!({})),
        ("get_shortcuts", json!({})),
        (
            "set_shortcut",
            json!({"command": "pad", "shortcut": "Ctrl+Shift+F9"}),
        ),
        ("clear_shortcut", json!({"command": "pad"})),
        ("reset_shortcuts", json!({"all": true})),
        ("list_parameters", json!({})),
        (
            "add_parameter",
            json!({"name": "H", "kind": "length", "value": 5}),
        ),
        ("list_parameters", json!({})),
        ("run_command", json!({"command": "edge_fillet"})),
        (
            "click_sub",
            json!({"feature": "Pad.1", "name": "Face(Pad.1:EndCap.1)"}),
        ),
        ("set_field", json!({"key": "f_fillet_radius", "value": 1})),
        ("preview", json!({})),
        ("cancel", json!({})),
        ("ok", json!({})),
        ("save_file", json!({})),
        ("export_file", json!({"format": "stl_binary"})),
        ("save_bug_report", json!({})),
        ("problem_report", json!({"action": "open"})),
        ("problem_report", json!({"action": "save"})),
        ("problem_report", json!({"action": "close"})),
        ("dismiss_notice", json!({})),
        ("stop_calls", json!({})),
        ("running_work", json!({})),
        ("messages", json!({})),
        (
            "try_variants",
            json!({"variants": [{}], "calls": [{"tool": "list_parameters"}]}),
        ),
        ("answer", json!({"answer": "cancel"})),
        ("set_language", json!({"language": "en"})),
    ];
    for (name, args) in explicit {
        check(&mut a, name, args);
    }
    // A long answer, and the rest of it.
    a.server
        .handler
        .answers
        .limit_to(kangal_mcp::answers::LIMIT);
    check(&mut a, "get_shortcuts", json!({}));
    check(
        &mut a,
        "read_more",
        json!({"answer": "a1", "at": "/commands", "from": 5}),
    );
    a.server.handler.answers.limit_to(0);
    // The vault tools, on a vault that holds a plate: each answer has its
    // structure, a refusal (Revise of an unreleased item) included.
    let storage = Box::new(kangal_mcp::storage::MemoryStorage::default());
    let mut v = Agent::with(Server::with_storage(storage));
    plate(&mut v);
    let item = |mut args: Value| {
        args["item"] = json!("Part1");
        args
    };
    let vault_calls: Vec<(&str, Value)> = vec![
        ("vault_attach", json!({"directory": "v", "create": true})),
        ("vault_save", json!({"comment": "first"})),
        ("vault_status", json!({})),
        ("vault_search", json!({"query": "Part"})),
        ("vault_history", item(json!({}))),
        // A part has no paper: the answer says so.
        ("vault_paper", item(json!({}))),
        ("vault_diff", item(json!({"from": "A.1"}))),
        ("vault_where_used", item(json!({}))),
        ("vault_impact", item(json!({}))),
        ("vault_open", item(json!({}))),
        ("vault_check_out", item(json!({}))),
        ("vault_check_in", json!({})),
        ("vault_check_out", item(json!({}))),
        ("vault_undo_check_out", json!({})),
        ("vault_promote", item(json!({}))),
        ("vault_demote", item(json!({}))),
        ("vault_revise", item(json!({}))),
        ("vault_make_baseline", item(json!({"name": "First"}))),
        ("vault_baselines", json!({})),
        ("vault_open_baseline", json!({"name": "First"})),
        (
            "vault_request_change",
            json!({"name": "C-1", "problem": "too thin", "items": ["Part1"]}),
        ),
        ("vault_move_change", json!({"name": "C-1"})),
        ("vault_changes", json!({})),
        ("vault_verify", json!({})),
    ];
    for (name, args) in vault_calls {
        check(&mut v, name, args);
    }
    // The other tools with any arguments that pass the argument check: a
    // refusal is a summary too.
    let last = ["new_document", "activate_document", "close_document"];
    let rest: Vec<String> = schemas
        .keys()
        .filter(|n| !covered.borrow().contains(*n) && !last.contains(&n.as_str()))
        .cloned()
        .collect();
    for name in rest.iter().map(String::as_str).chain(last) {
        let input = &schemas[name].1;
        let mut args = json!({});
        for key in input["required"].as_array().unwrap() {
            let key = key.as_str().unwrap();
            args[key] = dummy(&input["properties"][key]);
        }
        if name == "close_document" {
            args["discard"] = json!(true);
        }
        check(&mut a, name, args);
    }
    let file = a.call("export_settings", json!({}))["text"].clone();
    check(&mut a, "import_settings", json!({ "text": file }));
    let file = a.call("export_shortcuts", json!({}))["text"].clone();
    check(&mut a, "import_shortcuts", json!({ "text": file }));
    // A product's components (Q2).
    a.call("new_document", json!({"kind": "product"}));
    a.call("run_command", json!({"command": "asm_new_part"}));
    a.call("click_feature", json!({"feature": "Product1"}));
    check(&mut a, "list_components", json!({}));
    check(&mut a, "list_constraints", json!({}));
    // The studies of a part, and a graph over them.
    a.call("new_document", json!({"kind": "part"}));
    plate(&mut a);
    for (kind, tool) in [("analysis", "study_map"), ("graph", "graph_read")] {
        a.call("new_document", json!({"kind": kind}));
        if !a.call("get_state", json!({}))["active_command"].is_null() {
            a.call("ok", json!({}));
        }
        check(&mut a, tool, json!({}));
    }
    let missing: Vec<&String> = schemas
        .keys()
        .filter(|n| !covered.borrow().contains(*n))
        .collect();
    assert!(
        missing.is_empty(),
        "no structured answer checked for {missing:?}"
    );

    // The screenshot of a host with a window, and the answers of a busy
    // application: still running, and the last state.
    let png = [
        0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 2, 0, 0,
        0, 1, 0,
    ];
    let shot: Value =
        serde_json::from_str(&kangal_mcp::screenshot_response(&json!(1), Ok(&png))).unwrap();
    let structured = &shot["result"]["structuredContent"];
    assert_eq!(structured["width"], 512);
    assert_eq!(structured["height"], 256);
    let schema = kangal_mcp::tools::screenshot_definition()["outputSchema"].clone();
    kangal_mcp::output::validate(structured, &schema).unwrap();
    let still = json!({"still_running": true, "tool": "set_parameter", "waited_seconds": 30, "note": "goes on"});
    let call =
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"set_parameter"}}"#;
    let r: Value = serde_json::from_str(&{
        let busy = kangal_mcp::activity::Activity::new();
        busy.know_tools(kangal_mcp::activity::Tools {
            schemas: true,
            ..Default::default()
        });
        busy.tool_result(call, &still.to_string(), false).unwrap()
    })
    .unwrap();
    assert_eq!(r["result"]["structuredContent"], still);
    kangal_mcp::output::validate(&still, &schemas["set_parameter"].0).unwrap();
    let busy = kangal_mcp::activity::Activity::new().busy_state("a");
    kangal_mcp::output::validate(&busy, &schemas["get_state"].0).unwrap();
}

#[test]
fn faces_edges_and_vertices_are_taken_by_every_name_and_messages_give_the_names_back() {
    let mut a = Agent::new();
    plate(&mut a);
    // click_sub by a face's label, without the feature: a sketch on the top.
    a.call("run_command", json!({"command": "sketch"}));
    let r = a.call("click_sub", json!({"name": "Pad.1\\EndCap.1"}));
    assert_eq!(r["workbench"], "sketcher", "{r}");
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("click_empty", json!({}));
    // An unknown name says how names are written.
    let bad = a.try_call("click_sub", json!({"name": "Pad.1\\Side.99"}));
    assert!(bad.is_error, "{}", bad.text);
    assert!(bad.value["failed"]
        .as_str()
        .unwrap()
        .contains("<feature> Face.<n>"));
    // A selection trap by names: the top by its display name, the floor by
    // its label.
    let top_display = a.call(
        "find_subs",
        json!({"normal": [0, 0, 1], "made_by": "Pad.1"}),
    )["matches"][0]["display"]
        .as_str()
        .unwrap()
        .to_owned();
    a.call(
        "select_trapped",
        json!({"items": [{"name": top_display}, {"name": "Pocket.1\\EndCap.1"}]}),
    );
    let selection = a.call("get_state", json!({}))["selection"].clone();
    assert_eq!(selection.as_array().unwrap().len(), 2, "{selection}");
    a.call("click_empty", json!({}));
    // find_subs filters take labels too.
    let walls = a.call("find_subs", json!({"adjacent_to": "Pocket.1\\EndCap.1"}));
    assert_eq!(walls["count"], 4);
    // A selection box filled by names: two vertical edges of the block, one
    // by its display name, one by its topological name.
    let edge = |a: &mut Agent, at: [f64; 3], key: &str| {
        a.call(
            "find_subs",
            json!({"kind": "edge", "axis": [0, 0, 1], "near": at, "limit": 1}),
        )["matches"][0][key]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let first = edge(&mut a, [0.0, 0.0, 10.0], "display");
    let second = edge(&mut a, [0.0, 20.0, 10.0], "name");
    let before = a.volume();
    a.call("run_command", json!({"command": "edge_fillet"}));
    let r = a.call(
        "set_field",
        json!({"key": "f_fillet_objects", "value": [first, second]}),
    );
    assert!(r["error"].is_null(), "{r}");
    a.call("set_field", json!({"key": "f_fillet_radius", "value": 2}));
    a.call("ok", json!({}));
    let removed = 2.0 * 4.0 * (1.0 - std::f64::consts::PI / 4.0) * 20.0;
    assert!((before - a.volume() - removed).abs() < 1e-6);
    // A refusal that names faces gives their names: R25 on the top edge at
    // x = 40 does not fit, and the summary names the faces in every form.
    let end = a.call(
        "find_subs",
        json!({"normal": [1, 0, 0], "made_by": "Pad.1"}),
    )["matches"][0]["name"]
        .as_str()
        .unwrap()
        .to_owned();
    let top_edge = a.call("find_subs", json!({"between": ["Pad.1\\EndCap.1", end]}))["matches"][0]
        ["name"]
        .as_str()
        .unwrap()
        .to_owned();
    a.call("run_command", json!({"command": "edge_fillet"}));
    a.call(
        "set_field",
        json!({"key": "f_fillet_objects", "value": top_edge}),
    );
    a.call("set_field", json!({"key": "f_fillet_radius", "value": 25}));
    let refused = a.try_call("ok", json!({}));
    assert!(refused.is_error);
    let tools = a.rpc("tools/list", json!({}))["result"]["tools"].clone();
    let ok = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "ok")
        .unwrap();
    kangal_mcp::output::validate(&refused.value, &ok["outputSchema"]).unwrap();
    let named = refused.value["named_faces"].as_array().unwrap().clone();
    assert!(!named.is_empty(), "{}", refused.text);
    let note = refused.value["dialog"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["key"] == "f_fillet_state")
        .unwrap()["value"]
        .as_str()
        .unwrap()
        .to_owned();
    for face in &named {
        let label = face["label"].as_str().unwrap();
        assert!(note.contains(label), "{note} / {face}");
        assert!(
            face["name"].as_str().unwrap().starts_with("Face("),
            "{face}"
        );
        assert_eq!(face["body"], "PartBody");
    }
    // The blocking face can be picked by the name given.
    let blocking = named[0]["name"].as_str().unwrap();
    assert!(
        a.call("find_subs", json!({"of_face": blocking}))["count"]
            .as_u64()
            .unwrap()
            > 0
    );
    a.call("cancel", json!({}));
    // A feature that fails on update names the faces in get_state too: a
    // fillet of R4 on the top edge, then the block made 3 mm tall.
    a.call("run_command", json!({"command": "edge_fillet"}));
    a.call(
        "set_field",
        json!({"key": "f_fillet_objects", "value": top_edge}),
    );
    a.call("set_field", json!({"key": "f_fillet_radius", "value": 4}));
    a.call("ok", json!({}));
    a.call("activate", json!({"feature": "Pad.1"}));
    a.call("set_field", json!({"key": "f_length", "value": 3}));
    let r = a.try_call("ok", json!({}));
    let named = &r.value["named_faces"];
    assert!(
        named[0]["name"].as_str().unwrap().starts_with("Face("),
        "{}",
        r.text
    );
    let state = a.call("get_state", json!({}));
    let get_state = tools
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "get_state");
    kangal_mcp::output::validate(&state, &get_state.unwrap()["outputSchema"]).unwrap();
    let failed = &state["failed_features"][0];
    assert_eq!(&failed["faces"], named, "{failed}");
    let label = failed["faces"][0]["label"].as_str().unwrap();
    assert!(
        failed["reason"].as_str().unwrap().contains(label),
        "{failed}"
    );
    let row = state["tree"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == failed["feature"])
        .unwrap()
        .clone();
    assert_eq!(row["update_error_faces"], failed["faces"], "{row}");
}

#[test]
fn selection_and_field_changes_reply_with_a_short_dialog_that_says_whether_ok_can_make_the_feature()
{
    let mut a = Agent::new();
    plate(&mut a);
    // The dialog opens: the whole of it, with what OK needs.
    let r = a.call("run_command", json!({"command": "edge_fillet"}));
    let dialog = &r["dialog"];
    assert!(dialog["fields"].is_array(), "{r}");
    assert_eq!(dialog["can_ok"], false, "{r}");
    assert!(dialog["why_not"].is_string(), "{r}");
    // A click fills the box: the reply names only what changed.
    let edge = a.call(
        "find_subs",
        json!({"kind": "edge", "axis": [0, 0, 1], "near": [0, 0, 10], "limit": 1}),
    )["matches"][0]["display"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = a.call("click_sub", json!({"name": edge}));
    let short = &r["dialog"];
    assert_eq!(short["short"], true, "{r}");
    assert!(short.get("fields").is_none());
    assert_eq!(short["title"], "Edge Fillet Definition");
    assert_eq!(short["changed"].as_array().unwrap().len(), 1, "{r}");
    assert_eq!(short["changed"][0]["key"], "f_fillet_objects");
    assert_eq!(short["changed"][0]["filled"], edge.as_str());
    assert_eq!(short["can_ok"], true, "{r}");
    assert!(short.get("why_not").is_none());
    assert_eq!(short["active_box"], "f_fillet_objects");
    // The refinements stay empty until they are wanted.
    assert_eq!(
        short["empty_boxes"],
        json!([
            "f_between",
            "f_fillet_keep",
            "f_fillet_limits",
            "f_fillet_own",
            "f_fillet_setbacks"
        ])
    );
    // A radius that does not fit: the radius row and the note change, OK
    // cannot make it, the note says why and the largest that fits is offered.
    let r = a.call("set_field", json!({"key": "f_fillet_radius", "value": 25}));
    let short = &r["dialog"];
    let keys: Vec<&str> = short["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        ["f_fillet_radius", "f_fillet_state", "f_dress_largest"],
        "{r}"
    );
    assert_eq!(short["can_ok"], false);
    assert!(
        short["note"].as_str().unwrap().contains("does not fit"),
        "{r}"
    );
    assert!(
        short["why_not"].as_str().unwrap().contains("does not fit"),
        "{r}"
    );
    // verbose gives the whole dialog.
    let r = a.call(
        "set_field",
        json!({"key": "f_fillet_radius", "value": 2, "verbose": true}),
    );
    assert!(r["dialog"]["fields"].as_array().unwrap().len() >= 3, "{r}");
    assert_eq!(r["dialog"]["can_ok"], true);
    // An unchanged value changes nothing.
    let r = a.call("set_field", json!({"key": "f_fillet_radius", "value": 2}));
    assert_eq!(r["dialog"]["changed"], json!([]), "{r}");
    a.call("ok", json!({}));
    // A dialog that needs two inputs: Pocket before its profile is chosen
    // has the profile box empty and active.
    a.call("run_command", json!({"command": "pocket"}));
    let r = a.call("set_field", json!({"key": "f_length", "value": 4}));
    let short = &r["dialog"];
    assert_eq!(short["can_ok"], false, "{r}");
    // The Direction box is empty too: empty means Normal to profile.
    assert_eq!(
        short["empty_boxes"],
        json!(["f_profile", "f_direction"]),
        "{r}"
    );
    assert_eq!(short["active_box"], "f_profile");
    a.call("cancel", json!({}));
}

#[test]
fn a_feature_made_or_changed_reports_the_body_volume_before_after_and_the_delta_in_numbers() {
    let close = |v: &Value, x: f64| (v.as_f64().unwrap() - x).abs() < 1e-6;
    let mut a = Agent::new();
    sketch(
        &mut a,
        json!({"feature": "xy plane"}),
        &[("rectangle", [0.0, 0.0]), ("", [40.0, 20.0])],
    );
    a.call("run_command", json!({"command": "pad"}));
    // Changing a value in the open dialog makes no solid yet.
    let r = a.call("set_field", json!({"key": "f_length", "value": 20}));
    assert!(r.get("volumes").is_none(), "{r}");
    // The pad: 40 x 20 x 20 = 16000 mm3 from nothing.
    let r = a.call("ok", json!({}));
    let v = &r["volumes"][0];
    assert_eq!(r["volumes"].as_array().unwrap().len(), 1, "{r}");
    assert_eq!(v["body"], "PartBody");
    assert!(
        v["features"].as_array().unwrap().contains(&json!("Pad.1")),
        "{v}"
    );
    assert!(v["before"].is_null());
    assert!(
        close(&v["after"], 16000.0) && close(&v["delta"], 16000.0),
        "{v}"
    );
    assert!(v["bbox_before"].is_null());
    assert_eq!(v["bbox_after"]["max"], json!([40.0, 20.0, 20.0]));
    assert_eq!(v["volume_approximate"], false);
    // A pocket 10 x 10 x 5 in the top: -500, the box unchanged.
    let top = json!({"feature": "Pad.1", "name": "Face(Pad.1:EndCap.1)"});
    sketch(
        &mut a,
        top,
        &[("rectangle", [5.0, 5.0]), ("", [15.0, 15.0])],
    );
    a.call("run_command", json!({"command": "pocket"}));
    a.call("set_field", json!({"key": "f_length", "value": 5}));
    let r = a.call("ok", json!({}));
    let v = &r["volumes"][0];
    assert!(
        v["features"]
            .as_array()
            .unwrap()
            .contains(&json!("Pocket.1")),
        "{v}"
    );
    assert!(
        close(&v["before"], 16000.0) && close(&v["after"], 15500.0),
        "{v}"
    );
    assert!(close(&v["delta"], -500.0));
    assert_eq!(v["bbox_before"], v["bbox_after"]);
    // The pad made 30 tall: the pocket follows the top, 24000 - 500.
    a.call("activate", json!({"feature": "Pad.1"}));
    a.call("set_field", json!({"key": "f_length", "value": 30}));
    let r = a.call("ok", json!({}));
    let v = &r["volumes"][0];
    assert!(
        v["features"].as_array().unwrap().contains(&json!("Pad.1")),
        "{v}"
    );
    assert!(
        close(&v["before"], 15500.0) && close(&v["after"], 23500.0),
        "{v}"
    );
    assert!(close(&v["delta"], 8000.0));
    assert_eq!(v["bbox_after"]["max"], json!([40.0, 20.0, 30.0]));
    // get_state keeps the last change and the tool that made it; a call
    // that changes no solid leaves it.
    a.call("click_empty", json!({}));
    let state = a.call("get_state", json!({}));
    let last = &state["last_volume_change"];
    assert_eq!(last["tool"], "ok", "{last}");
    assert_eq!(last["volumes"][0], *v);
    // Undo gives the numbers back.
    let r = a.call("run_command", json!({"command": "undo"}));
    assert!(close(&r["volumes"][0]["delta"], -8000.0), "{r}");
}
