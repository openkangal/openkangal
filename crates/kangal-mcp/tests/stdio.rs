// SPDX-License-Identifier: AGPL-3.0-or-later
//! The `openkangal-mcp` binary over real stdin / stdout.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

kangal_commands::install_for_tests!();

#[test]
fn the_binary_speaks_newline_delimited_json_rpc() {
    let dir = std::env::temp_dir().join(format!("openkangal-mcp-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("block.kpart");
    let path = file.to_str().unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_openkangal-mcp"))
        // Recovery records go to the test's folder, not the user's.
        .env("OPENKANGAL_RECOVERY_DIR", dir.join("recovery"))
        .env("OPENKANGAL_GEOMETRY_DIR", dir.join("geometry"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // Not read here: a full pipe would stop the server.
        .stderr(Stdio::inherit())
        .spawn()
        .expect("the binary starts");
    let call = |id: i64, name: &str, args: Value| {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}})
            .to_string()
    };
    let messages = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}}).to_string(),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string(),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}).to_string(),
        "{this is not json".to_owned(),
        call(3, "run_command", json!({"command": "sketch"})),
        call(4, "click_feature", json!({"feature": "xy plane"})),
        call(5, "run_command", json!({"command": "rectangle"})),
        call(6, "sketch_point", json!({"x": 0, "y": 0})),
        call(7, "sketch_point", json!({"x": 40, "y": 20})),
        call(8, "run_command", json!({"command": "exit_sketch"})),
        call(9, "run_command", json!({"command": "pad"})),
        call(10, "ok", json!({})),
        call(11, "save_file", json!({"path": path})),
        call(12, "run_command", json!({"command": "new"})),
        call(13, "open_file", json!({"path": path})),
        call(14, "get_state", json!({})),
    ];
    {
        let stdin = child.stdin.as_mut().unwrap();
        for m in &messages {
            writeln!(stdin, "{m}").unwrap();
        }
    }
    drop(child.stdin.take());
    let replies: Vec<Value> = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map(|l| {
            serde_json::from_str(&l.unwrap()).expect("every stdout line is a JSON-RPC message")
        })
        .collect();
    let status = child.wait().unwrap();
    assert!(status.success());

    // Every request is answered, the notification is not, in order.
    let ids: Vec<Value> = replies.iter().map(|r| r["id"].clone()).collect();
    let mut expected = vec![json!(1), json!(2), Value::Null];
    expected.extend((3..=14).map(|i| json!(i)));
    assert_eq!(ids, expected);
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-03-26");
    assert!(replies[1]["result"]["tools"].as_array().unwrap().len() >= 25);
    assert_eq!(replies[2]["error"]["code"], -32700);
    for r in &replies[3..] {
        assert_eq!(r["result"]["isError"], false, "{r}");
    }
    let text = |r: &Value| -> Value {
        serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    assert_eq!(text(&replies[11])["notes"][0], format!("saved {path}"));
    assert_eq!(text(&replies[13])["notes"][0], format!("opened {path}"));
    let state = text(&replies[14]);
    assert_eq!(state["document"]["name"], "block");
    assert!((state["solids"][0]["volume"].as_f64().unwrap() - 16000.0).abs() < 1e-6);
    assert!(std::fs::read_to_string(&file)
        .unwrap()
        .contains("\"kpart\""));
    let _ = std::fs::remove_dir_all(&dir);
}

/// With logging at debug, stdout still carries only JSON-RPC: the log goes
/// to stderr and the file (docs/design/diagnostics.md).
#[test]
fn stdout_stays_json_rpc_with_logging_at_debug() {
    let dir = std::env::temp_dir().join(format!("openkangal-mcp-log-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let log_file = dir.join("mcp.log");
    let mut child = Command::new(env!("CARGO_BIN_EXE_openkangal-mcp"))
        .env("OPENKANGAL_RECOVERY_DIR", dir.join("recovery"))
        .env("OPENKANGAL_GEOMETRY_DIR", dir.join("geometry"))
        .env("OPENKANGAL_LOG", "debug")
        .env("OPENKANGAL_LOG_FILE", &log_file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let call = |id: i64, name: &str, args: Value| {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}})
            .to_string()
    };
    let messages = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}}).to_string(),
        call(2, "run_command", json!({"command": "sketch"})),
        call(3, "click_feature", json!({"feature": "xy plane"})),
        call(4, "run_command", json!({"command": "rectangle"})),
        call(5, "sketch_point", json!({"x": 0, "y": 0})),
        call(6, "sketch_point", json!({"x": 40, "y": 20})),
        call(7, "run_command", json!({"command": "exit_sketch"})),
        call(8, "run_command", json!({"command": "pad"})),
        call(9, "set_field", json!({"key": "f_length", "value": 10})),
        call(10, "ok", json!({})),
        call(11, "get_state", json!({})),
    ];
    {
        let stdin = child.stdin.as_mut().unwrap();
        for m in &messages {
            writeln!(stdin, "{m}").unwrap();
        }
    }
    drop(child.stdin.take());
    // Read beside stdout: a full pipe would stop the server.
    let mut log = child.stderr.take().unwrap();
    let log = std::thread::spawn(move || {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut log, &mut text).unwrap();
        text
    });
    let replies: Vec<Value> = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map(|l| {
            let l = l.unwrap();
            serde_json::from_str(&l).unwrap_or_else(|_| panic!("not JSON on stdout: {l}"))
        })
        .collect();
    let stderr = log.join().unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(replies.len(), messages.len());
    assert!(replies.iter().all(|r| r["jsonrpc"] == "2.0"));
    // Debug lines went to stderr and the file.
    assert!(
        stderr.contains("DEBUG kangal_core::update: update took"),
        "{stderr}"
    );
    let file = std::fs::read_to_string(&log_file).unwrap();
    assert!(file.contains("DEBUG kangal_core::update"), "{file}");
    let _ = std::fs::remove_dir_all(&dir);
}
