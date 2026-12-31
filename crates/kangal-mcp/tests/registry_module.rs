// SPDX-License-Identifier: AGPL-3.0-or-later
//! A module that is not built in (D2) is offered to agents like any tool:
//! `list_commands`, the search, `get_tool_help` and `run_command`, with no
//! change to the MCP server. Its own test binary, so the extra module never
//! leaks into the other tests.

#[path = "../../kangal-commands/tests/support/dummy_module.rs"]
mod dummy;

use kangal_core::registry::{install, registry};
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
    install(&[dummy::MODULE]);
    assert!(
        registry().problems().is_empty(),
        "{:?}",
        registry().problems()
    );
    let mut s = Server::new();
    s.handler.answers.limit_to(0);
    s.handle(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#);
    s
}

#[test]
fn an_agent_sees_and_runs_a_registered_module_s_tool() {
    let mut s = server();
    let (list, _, err) = call(&mut s, "list_commands", json!({"full": true}));
    assert!(!err);
    let row = list["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == dummy::ID)
        .expect("listed")
        .clone();
    assert_eq!(row["name"], "Dummy Tool");
    assert_eq!(row["ribbon_group"], "tb_dummy");
    assert_eq!(row["workbench"], "part_design");
    let (hits, text, _) = call(&mut s, "list_commands", json!({"query": "dummy"}));
    assert!(text.contains(dummy::ID), "{hits}");
    let (help, _, err) = call(&mut s, "get_tool_help", json!({"command": dummy::ID}));
    assert!(!err);
    assert_eq!(help["name"], "Dummy Tool");
    let (_, text, err) = call(&mut s, "run_command", json!({"command": dummy::ID}));
    assert!(!err, "{text}");
    assert!(text.contains("Press OK to finish the dummy tool"), "{text}");
}
