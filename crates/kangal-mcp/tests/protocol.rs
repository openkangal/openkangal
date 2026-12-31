// SPDX-License-Identifier: AGPL-3.0-or-later
//! The JSON-RPC / MCP protocol subset, against `Server::handle`.

use kangal_mcp::{code, Server, PROTOCOL_VERSIONS};
use serde_json::{json, Value};

kangal_commands::install_for_tests!();

fn send(server: &mut Server, message: Value) -> Option<Value> {
    server
        .handle(&message.to_string())
        .map(|r| serde_json::from_str(&r).expect("responses are JSON"))
}

fn request(server: &mut Server, id: i64, method: &str, params: Value) -> Value {
    send(
        server,
        json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
    )
    .expect("a request is answered")
}

fn error_code(reply: &Value) -> i64 {
    reply["error"]["code"]
        .as_i64()
        .unwrap_or_else(|| panic!("not an error: {reply}"))
}

#[test]
fn initialize_negotiates_the_protocol_version() {
    let mut s = Server::new();
    for version in PROTOCOL_VERSIONS {
        let r = request(
            &mut s,
            1,
            "initialize",
            json!({"protocolVersion": version, "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}),
        );
        assert_eq!(r["jsonrpc"], "2.0");
        assert_eq!(r["id"], 1);
        assert_eq!(
            r["result"]["protocolVersion"], *version,
            "a supported version is accepted"
        );
        let offers = json!({"tools": {"listChanged": false}, "resources": {}, "prompts": {}});
        assert_eq!(r["result"]["capabilities"], offers);
        assert_eq!(r["result"]["serverInfo"]["name"], "openkangal");
        assert!(r["result"]["serverInfo"]["version"].is_string());
    }
    let r = request(
        &mut s,
        2,
        "initialize",
        json!({"protocolVersion": "1999-01-01"}),
    );
    assert_eq!(
        r["result"]["protocolVersion"], "2025-06-18",
        "else the latest"
    );
    let r = request(&mut s, 3, "initialize", json!({}));
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(s.handler.protocol_version.as_deref(), Some("2025-06-18"));
}

#[test]
fn notifications_are_never_answered() {
    let mut s = Server::new();
    for method in [
        "notifications/initialized",
        "notifications/cancelled",
        "notifications/unknown",
        "tools/call",
        "no/such/method",
    ] {
        assert_eq!(
            send(
                &mut s,
                json!({"jsonrpc": "2.0", "method": method, "params": {"name": "run_command", "arguments": {"command": "sketch"}}})
            ),
            None,
            "{method}"
        );
    }
    assert_eq!(
        s.workspace.active_id(),
        None,
        "a notification does not run a tool"
    );
    // Responses from the client (we never send requests) are ignored too.
    assert_eq!(
        send(&mut s, json!({"jsonrpc": "2.0", "id": 5, "result": {}})),
        None
    );
}

#[test]
fn ping_and_unknown_methods() {
    let mut s = Server::new();
    let r = request(&mut s, 7, "ping", Value::Null);
    assert_eq!(r, json!({"jsonrpc": "2.0", "id": 7, "result": {}}));
    let r = request(&mut s, 8, "sampling/list", json!({}));
    assert_eq!(error_code(&r), code::METHOD_NOT_FOUND);
    assert_eq!(r["id"], 8);
    // String ids are echoed as they came.
    let r = send(
        &mut s,
        json!({"jsonrpc": "2.0", "id": "abc", "method": "ping"}),
    )
    .unwrap();
    assert_eq!(r["id"], "abc");
}

#[test]
fn malformed_messages_get_json_rpc_errors() {
    let mut s = Server::new();
    let r: Value = serde_json::from_str(&s.handle("{not json").unwrap()).unwrap();
    assert_eq!(error_code(&r), code::PARSE_ERROR);
    assert_eq!(r["id"], Value::Null);

    for bad in [
        json!(42),
        json!({"id": 1, "method": "ping"}),
        json!({"jsonrpc": "1.0", "id": 1, "method": "ping"}),
        json!({"jsonrpc": "2.0", "id": 1}),
        json!({"jsonrpc": "2.0", "id": {"x": 1}, "method": "ping"}),
        json!([]),
    ] {
        let r = send(&mut s, bad.clone()).expect("answered");
        assert_eq!(error_code(&r), code::INVALID_REQUEST, "{bad}");
    }
}

#[test]
fn batches_answer_each_request() {
    let mut s = Server::new();
    let r = send(
        &mut s,
        json!([
            {"jsonrpc": "2.0", "id": 1, "method": "ping"},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "nope"},
        ]),
    )
    .unwrap();
    let r = r.as_array().unwrap();
    assert_eq!(r.len(), 2);
    assert_eq!(r[0]["id"], 1);
    assert_eq!(error_code(&r[1]), code::METHOD_NOT_FOUND);
}

#[test]
fn every_tool_has_a_name_a_description_and_an_object_schema() {
    let mut s = Server::new();
    s.handler.list_all();
    let r = request(&mut s, 1, "tools/list", json!({}));
    let tools = r["result"]["tools"].as_array().unwrap();
    assert!(tools.len() >= 25, "{} tools", tools.len());
    let mut names = Vec::new();
    for t in tools {
        let name = t["name"].as_str().expect("name");
        assert!(
            !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
            "snake_case: {name}"
        );
        assert!(
            t["description"].as_str().is_some_and(|d| d.len() > 20),
            "{name}"
        );
        let schema = &t["inputSchema"];
        assert_eq!(schema["type"], "object", "{name}");
        let props = schema["properties"].as_object().expect("properties");
        for (key, prop) in props {
            assert!(prop.is_object(), "{name}.{key}");
            assert!(prop.get("type").is_some(), "{name}.{key} has a type");
        }
        for req in schema["required"].as_array().expect("required") {
            assert!(
                props.contains_key(req.as_str().unwrap()),
                "{name}: required {req} is a property"
            );
        }
        names.push(name.to_owned());
    }
    let count = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), count, "names are unique");
    for wanted in [
        "get_state",
        "list_commands",
        "run_command",
        "click_feature",
        "click_sub",
        "list_subs",
        "click_empty",
        "activate",
        "sketch_point",
        "sketch_hover",
        "click_element",
        "click_frame",
        "click_point",
        "click_constraint",
        "edit_constraint",
        "edit_point",
        "drag",
        "set_field",
        "ok",
        "cancel",
        "open_file",
        "save_file",
        "get_document_text",
        "get_format_spec",
        "load_document_text",
        "answer",
        "dismiss_notice",
        "render",
        "render_shaded",
        "pick_point",
    ] {
        assert!(names.iter().any(|n| n == wanted), "{wanted}");
    }
}

#[test]
fn tool_errors_are_results_protocol_errors_are_errors() {
    let mut s = Server::new();
    // Unknown tool: a protocol error.
    let r = request(
        &mut s,
        1,
        "tools/call",
        json!({"name": "no_such_tool", "arguments": {}}),
    );
    assert_eq!(error_code(&r), code::INVALID_PARAMS);
    // No tool name, or arguments that are not an object: protocol errors.
    let r = request(&mut s, 2, "tools/call", json!({"arguments": {}}));
    assert_eq!(error_code(&r), code::INVALID_PARAMS);
    let r = request(
        &mut s,
        3,
        "tools/call",
        json!({"name": "get_state", "arguments": [1]}),
    );
    assert_eq!(error_code(&r), code::INVALID_PARAMS);

    // A tool that cannot do what it is asked: a result with isError.
    let r = request(
        &mut s,
        4,
        "tools/call",
        json!({"name": "click_feature", "arguments": {"feature": "Nope.7"}}),
    );
    assert_eq!(r["result"]["isError"], true);
    let text = r["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("no feature named 'Nope.7'"), "{text}");
    let r = request(
        &mut s,
        5,
        "tools/call",
        json!({"name": "run_command", "arguments": {"command": "line"}}),
    );
    assert_eq!(r["result"]["isError"], true, "line is a Sketcher command");
    let r = request(
        &mut s,
        6,
        "tools/call",
        json!({"name": "ok", "arguments": {}}),
    );
    assert_eq!(r["result"]["isError"], true);

    // A successful call.
    let r = request(&mut s, 7, "tools/call", json!({"name": "get_state"}));
    assert_eq!(r["result"]["isError"], false);
    assert_eq!(r["result"]["content"][0]["type"], "text");
    let state: Value =
        serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(state["prompt"], "Select an object or a command");
    assert_eq!(state["workbench"], "part_design");
}

#[test]
fn a_host_with_a_window_takes_screenshot_calls_itself() {
    use kangal_mcp::{screenshot_response, Outcome};
    let mut s = Server::new();
    let shot = json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "screenshot", "arguments": {}}});
    // Headless: handled here, as a tool error.
    assert!(matches!(
        s.handler
            .handle_message(&mut s.workspace, &shot.to_string()),
        Outcome::Reply(Some(_))
    ));
    s.handler.screenshots = true;
    let names: Vec<String> = request(&mut s, 1, "tools/list", json!({}))["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect();
    assert!(names.contains(&"screenshot".to_owned()));
    assert_eq!(
        s.handler
            .handle_message(&mut s.workspace, &shot.to_string()),
        Outcome::Screenshot(json!(4), 1.0)
    );
    let half = json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "screenshot", "arguments": {"scale": 0.5}}});
    assert_eq!(
        s.handler
            .handle_message(&mut s.workspace, &half.to_string()),
        Outcome::Screenshot(json!(5), 0.5)
    );
    // Other messages are answered as by `handle`.
    assert_eq!(
        s.handler
            .handle_message(&mut s.workspace, r#"{"jsonrpc":"2.0","method":"x"}"#),
        Outcome::Reply(None)
    );
    // In a batch the host cannot take it: a tool error.
    let batch = s.handle(&json!([shot]).to_string()).unwrap();
    let batch: Value = serde_json::from_str(&batch).unwrap();
    assert_eq!(batch[0]["result"]["isError"], true);

    let ok: Value = serde_json::from_str(&screenshot_response(&json!(4), Ok(b"PNG"))).unwrap();
    assert_eq!(ok["id"], 4);
    assert_eq!(ok["result"]["isError"], false);
    assert_eq!(ok["result"]["content"][0]["type"], "image");
    assert_eq!(ok["result"]["content"][0]["mimeType"], "image/png");
    assert_eq!(ok["result"]["content"][0]["data"], "UE5H");
    let failed: Value =
        serde_json::from_str(&screenshot_response(&json!("a"), Err("no".into()))).unwrap();
    assert_eq!(failed["result"]["isError"], true);
    assert_eq!(failed["result"]["content"][0]["text"], "no");
}
