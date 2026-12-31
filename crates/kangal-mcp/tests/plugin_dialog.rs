// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dialog of a plugin's command over MCP: its title in words, and a
//! file row that takes the text of the file.

use kangal_mcp::Server;
use kangal_plugin::{Files, Found};
use serde_json::{json, Value};

kangal_commands::install_for_tests!();

const COUNT: &str = "plugin_lines__count";
const PLUGIN: &str = r#"{
  "openkangal_plugin": 1, "id": "lines", "name": "Lines", "version": "1",
  "commands": [{"id": "count", "name": "Count Lines", "help": "Counts lines.",
    "script": "s.txt",
    "rows": [{"key": "of", "label": "Points", "kind": "file"}]}]
}"#;

const POST: &str = "plugin_posts__post";
const POSTS: &str = r#"{
  "openkangal_plugin": 1, "id": "posts", "name": "Posts", "version": "1",
  "may": ["change_document"],
  "commands": [{"id": "post", "name": "Post", "help": "A post.", "script": "s.txt",
    "rows": [{"key": "high", "label": "Height", "kind": "length", "value": 5}]}]
}"#;
const POST_SCRIPT: &str = r#"
run("sketch");
click(feature("xy plane"));
run("circle");
point(0, 0);
point(3, 0);
run("exit_sketch");
run("pad");
set("f_length", value("high"));
ok();
rename(made("Pad", 1), "Post");
"#;

/// Calls tool `name`; its text, and whether it is an error.
fn answer(server: &mut Server, name: &str, args: Value) -> (String, bool) {
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                     "params": {"name": name, "arguments": args}});
    let reply = server.handle(&msg.to_string()).unwrap();
    let reply: Value = serde_json::from_str(&reply).unwrap();
    let text = reply["result"]["content"][0]["text"].as_str();
    let text = text.unwrap_or_else(|| panic!("{name}: {reply}"));
    (text.to_owned(), reply["result"]["isError"] == true)
}

/// The text of a call that must be no error.
fn call(server: &mut Server, name: &str, args: Value) -> String {
    let (text, error) = answer(server, name, args);
    assert!(!error, "{name}: {text}");
    text
}

fn server() -> Server {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let script = r#"if value("of") != "1;2" { fail("another text"); } print("read");"#;
        let found = |folder: &str, plugin: &str, script: &str| Found {
            folder: folder.into(),
            files: Files::from([
                ("plugin.json".to_owned(), plugin.to_owned()),
                ("s.txt".to_owned(), script.to_owned()),
            ]),
            ..Found::default()
        };
        let list = vec![
            found("lines", PLUGIN, script),
            found("posts", POSTS, POST_SCRIPT),
        ];
        let on = r#"{"lines": [], "posts": ["change_document"]}"#;
        assert!(kangal_plugin::start(list, Some(on)));
    });
    let mut s = Server::new();
    s.handle(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#);
    s
}

#[test]
fn a_file_row_takes_the_text_of_the_file() {
    let mut s = server();
    let opened = call(&mut s, "run_command", json!({"command": COUNT}));
    assert!(opened.contains("\"Count Lines\""), "{opened}");
    assert!(!opened.contains("count_title"), "{opened}");
    let row = format!("{COUNT}__of");
    let filled = json!({"key": row, "value": "1;2", "file_name": "points.csv"});
    let after = call(&mut s, "set_field", filled);
    assert!(after.contains("points.csv"), "{after}");
    assert!(!after.contains("chosen in the window"), "{after}");
    let done = call(&mut s, "ok", json!({}));
    assert!(done.contains("Count Lines: done"), "{done}");
}

#[test]
fn changes_made_by_hand_are_an_error_that_names_the_way() {
    let mut s = server();
    call(&mut s, "run_command", json!({"command": POST}));
    call(&mut s, "ok", json!({}));
    call(&mut s, "click_feature", json!({"feature": "Post"}));
    call(&mut s, "run_command", json!({"command": "result_alone"}));
    call(&mut s, "set_field", json!({"key": "f_length", "value": 20}));
    call(&mut s, "ok", json!({}));
    let opened = call(&mut s, "activate", json!({"feature": "Post"}));
    assert!(opened.contains("f_plugin_by_hand"), "{opened}");
    let (why, error) = answer(&mut s, "ok", json!({}));
    assert!(error, "{why}");
    assert!(why.contains("Post:"), "{why}");
    assert!(
        why.contains("set_field 'f_plugin_replace' to true"),
        "{why}"
    );
    let agreed = json!({"key": "f_plugin_replace", "value": true});
    call(&mut s, "set_field", agreed);
    let done = call(&mut s, "ok", json!({}));
    assert!(done.contains("Post: done"), "{done}");
}

#[test]
fn an_agent_sees_the_plugins_and_what_a_person_must_do() {
    let mut s = server();
    let all: Value = serde_json::from_str(&call(&mut s, "plugins", json!({}))).unwrap();
    let plugins = all["plugins"].as_array().unwrap();
    let posts = plugins.iter().find(|p| p["id"] == "posts").unwrap();
    assert_eq!(posts["on"], true);
    assert_eq!(posts["may"], json!(["change_document"]));
    assert_eq!(posts["commands"][0]["command"], POST);
    assert!(posts["problem"].is_null());
    let (why, error) = answer(&mut s, "plugins", json!({"read_materials": "nobody"}));
    assert!(error && why.contains("nobody"), "{why}");
}
