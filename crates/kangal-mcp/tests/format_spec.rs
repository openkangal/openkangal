// SPDX-License-Identifier: AGPL-3.0-or-later
//! The file format specification and the document identity, through tool calls
//! only. (The server has no MCP resources capability, so the specification is
//! a tool.)

use kangal_mcp::Server;
use serde_json::{json, Value};

kangal_commands::install_for_tests!();

/// Calls tool `name`; returns (text parsed as JSON or Null, text, isError).
fn call(server: &mut Server, name: &str, args: Value) -> (Value, String, bool) {
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                     "params": {"name": name, "arguments": args}});
    let reply: Value = serde_json::from_str(&server.handle(&msg.to_string()).unwrap()).unwrap();
    assert!(reply["error"].is_null(), "{name}: {reply}");
    let text = reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_owned();
    let value = serde_json::from_str(&text).unwrap_or(Value::Null);
    (value, text, reply["result"]["isError"].as_bool().unwrap())
}

fn server() -> Server {
    let mut s = Server::new();
    s.handler.answers.limit_to(0);
    s.handle(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#);
    s
}

#[test]
fn an_agent_reads_the_specification_and_the_schema() {
    let mut s = server();
    let (_, spec, err) = call(&mut s, "get_format_spec", json!({}));
    assert!(!err);
    assert!(spec.contains("# The `.kpart` file format"));
    assert!(spec.contains("application/vnd.openkangal.part+json"));
    // The generated field reference is part of it.
    assert!(spec.contains("#### Extrusion") && spec.contains("`piece`"));
    let (same, _, _) = call(&mut s, "get_format_spec", json!({"part": "spec"}));
    assert_eq!(same, Value::Null, "the specification is Markdown, not JSON");

    let (schema, _, err) = call(&mut s, "get_format_spec", json!({"part": "schema"}));
    assert!(!err);
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert!(schema["$defs"]["Curve2"].is_object());

    let (_, text, err) = call(&mut s, "get_format_spec", json!({"part": "pdf"}));
    assert!(err && text.contains("'spec' or 'schema'"));
}

#[test]
fn get_state_names_the_document_id_and_the_format_version() {
    let mut s = server();
    let (state, _, _) = call(&mut s, "get_state", json!({}));
    let id = state["document"]["id"].as_str().unwrap().to_owned();
    assert_eq!(id.len(), 36);
    assert_eq!(state["document"]["format"]["name"], "kpart");
    assert_eq!(
        state["document"]["format"]["version"],
        kangal_core::doc::FORMAT_VERSION
    );
    // The text an agent gets carries the same id and loads back as the same document.
    let (_, text, _) = call(&mut s, "get_document_text", json!({}));
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["id"], id.as_str());
    let mut other = server();
    call(&mut other, "load_document_text", json!({"text": text}));
    let (state, _, _) = call(&mut other, "get_state", json!({}));
    assert_eq!(state["document"]["id"], id.as_str());
}

#[test]
fn an_agent_sees_the_properties_dialog() {
    let mut s = server();
    let (r, _, err) = call(&mut s, "run_command", json!({"command": "properties"}));
    assert!(!err, "{r}");
    let fields = r["dialog"]["fields"].as_array().unwrap();
    let get = |key: &str| fields.iter().find(|f| f["key"] == key).unwrap().clone();
    assert_eq!(get("f_prop_format")["type"], "text");
    assert_eq!(
        get("f_prop_format")["value"],
        format!("kpart, version {}", kangal_core::doc::FORMAT_VERSION)
    );
    assert_eq!(get("f_prop_features")["type"], "count");
    let (_, text, err) = call(
        &mut s,
        "set_field",
        json!({"key": "f_prop_id", "value": "x"}),
    );
    assert!(err && text.contains("read-only"), "{text}");
    call(&mut s, "ok", json!({}));
}
