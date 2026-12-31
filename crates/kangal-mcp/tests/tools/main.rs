// SPDX-License-Identifier: AGPL-3.0-or-later
//! Driving OpenKangal through tool calls only, like an agent.

use kangal_core::workbench::commands;
use kangal_mcp::storage::MemoryStorage;
use kangal_mcp::Server;
use serde_json::{json, Value};

kangal_commands::install_for_tests!();

mod analysis;
mod bodies;
mod commands;
mod design_graph;
mod dialog_texts;
mod documents_out;
mod drawings;
mod dress_up;
mod first_minutes;
mod graph_canvas;
mod late_previews;
mod macros;
mod names_elsewhere;
mod parameters;
mod persons_own;
mod pictures;
mod places;
mod point_in_answers;
mod problem_report;
mod program_window;
mod ready_graphs;
mod root_folder;
mod run_list;
mod session;
mod settings;
mod sketch_references;
mod sketcher;
mod solids;
mod surfaces;
mod tree;
mod variants;
mod vault;
mod window_ways;
use solids::{dialog_field, pocket_on_top, reading};
use tree::{round_pocket, tree_row};

struct Agent {
    server: Server,
    next_id: i64,
}

/// A tool reply: its text parsed as JSON when it is JSON, and isError.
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
        a.server.handler.answers.limit_to(0);
        let r = a.rpc("initialize", json!({"protocolVersion": "2025-06-18"}));
        assert!(r["result"].is_object());
        assert_eq!(
            a.server
                .handle(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
            None
        );
        a
    }

    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let msg = json!({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params});
        let reply: Value =
            serde_json::from_str(&self.server.handle(&msg.to_string()).unwrap()).unwrap();
        assert_eq!(reply["id"], self.next_id);
        reply
    }

    fn try_call(&mut self, name: &str, args: Value) -> Reply {
        let r = self.rpc("tools/call", json!({"name": name, "arguments": args}));
        assert!(r["error"].is_null(), "{name}: protocol error {r}");
        let text = r["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned();
        Reply {
            value: serde_json::from_str(&text).unwrap_or(Value::Null),
            text,
            is_error: r["result"]["isError"].as_bool().unwrap(),
        }
    }

    /// A call that must succeed.
    fn call(&mut self, name: &str, args: Value) -> Value {
        let r = self.try_call(name, args.clone());
        assert!(!r.is_error, "{name} {args} failed: {}", r.text);
        r.value
    }

    fn state(&mut self) -> Value {
        self.call("get_state", json!({}))
    }

    fn volume(&mut self) -> f64 {
        let state = self.state();
        state["solids"][0]["volume"].as_f64().expect("one solid")
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Sketch on the xy plane, a 40 x 20 rectangle, Pad (default length 20).
fn padded_rectangle(a: &mut Agent) {
    let r = a.call("run_command", json!({"command": "sketch"}));
    assert_eq!(r["prompt"], "Select a plane or a planar face");
    let r = a.call("click_feature", json!({"feature": "xy plane"}));
    assert_eq!(r["workbench"], "sketcher");
    assert!(
        r["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c.as_str().unwrap().contains("added feature Sketch.1")),
        "{r}"
    );
    a.call("run_command", json!({"command": "rectangle"}));
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    let r = a.call("sketch_point", json!({"x": 40, "y": 20}));
    let changes = r["changes"].as_array().unwrap();
    assert!(
        changes
            .iter()
            .any(|c| c.as_str().unwrap().starts_with("added element Line.1")),
        "{r}"
    );
    let r = a.call("run_command", json!({"command": "exit_sketch"}));
    assert_eq!(r["workbench"], "part_design");
    let r = a.call("run_command", json!({"command": "pad"}));
    assert_eq!(r["active_command"], "pad");
    let profile = &r["dialog"]["fields"][2];
    assert_eq!(profile["key"], "f_profile");
    assert_eq!(profile["filled"], "Sketch.1", "selection -> command");
    let r = a.call("ok", json!({}));
    assert!(
        r["changes"].as_array().unwrap().iter().any(|c| c
            .as_str()
            .unwrap()
            .starts_with("added solid PartBody: volume 16000")),
        "{r}"
    );
}

/// Storage whose contents the test can read after the server took it.
#[derive(Clone, Default)]
struct SharedStorage(kangal_core::held::Shared<std::collections::BTreeMap<String, Vec<u8>>>);

impl kangal_mcp::storage::Storage for SharedStorage {
    fn read(&mut self, location: &str) -> Result<String, String> {
        self.0
            .borrow()
            .get(location)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .ok_or_else(|| format!("{location}: no such file"))
    }

    fn write(&mut self, location: &str, text: &str) -> Result<(), String> {
        self.0
            .borrow_mut()
            .insert(location.to_owned(), text.as_bytes().to_vec());
        Ok(())
    }

    fn write_bytes(&mut self, location: &str, bytes: &[u8]) -> Result<(), String> {
        self.0
            .borrow_mut()
            .insert(location.to_owned(), bytes.to_vec());
        Ok(())
    }
}
