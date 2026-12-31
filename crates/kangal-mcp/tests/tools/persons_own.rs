// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stays with the person at the window while an agent works in it
//! (docs/design/mcp.md, "Security"): files outside the agent's folder, where
//! the program connects, the folders the window reads by itself.

use super::*;
use kangal_mcp::storage::FileSystem;

const POINTS: &str = "0;0;0\n10;0;0\n20;5;0\n";

/// A table curve that follows `file`, as the text of a part.
fn follows(file: &str) -> String {
    let mut s = kangal_core::session::Session::new();
    assert!(s.run("gsd_table_curve"));
    assert!(s.import_file(file, POINTS.as_bytes()), "{:?}", s.error);
    s.ok();
    assert!(
        s.error.is_none() && s.active_id().is_none(),
        "{:?}",
        s.error
    );
    s.document_text()
}

/// An agent in the window of a person, its files kept to `root`.
fn in_a_window(root: &std::path::Path) -> Agent {
    let files = FileSystem::rooted(root).unwrap();
    let mut a = Agent::with(Server::with_storage(Box::new(files)));
    a.server.handler.headless = false;
    a
}

#[test]
fn the_window_reads_no_file_for_an_agent() {
    let base =
        std::env::temp_dir().join(format!("kangal-own-{}", kangal_core::platform::new_uuid()));
    let root = base.join("root");
    std::fs::create_dir_all(&root).unwrap();
    let secret = base.join("secret.csv");
    let secret = secret.to_str().unwrap();
    std::fs::write(secret, "0;0;0\n7654.25;0;0\n").unwrap();
    std::fs::write(root.join("mine.csv"), "0;0;0\n3456.75;0;0\n").unwrap();

    let mut a = in_a_window(&root);
    a.call("load_document_text", json!({"text": follows(secret)}));
    let r = a.try_call("run_command", json!({"command": "update"}));
    assert!(r.text.contains("was not read"), "it is told: {}", r.text);
    let ws = &mut a.server.workspace;
    for again in [false, true] {
        assert!(ws.linked_files_to_read(again).is_empty(), "{again}");
    }
    assert!(!ws.document_text().contains("7654.25"));
    // The person may ask for it themselves.
    assert!(ws.run("update"));
    assert_eq!(ws.linked_files_to_read(false), [secret]);
    ws.linked_file(secret, Some(b"0;0;0\n7654.25;0;0\n"));
    assert!(ws.document_text().contains("7654.25"));
    assert_eq!(ws.linked_files_to_read(true), [secret], "and follow it");

    // What an agent chose is not followed by the window either.
    let mut a = in_a_window(&root);
    a.call("run_command", json!({"command": "gsd_table_curve"}));
    let ws = &mut a.server.workspace;
    {
        let _agent = kangal_core::acting::agent(true);
        assert!(ws.import_file(secret, POINTS.as_bytes()));
        ws.ok();
    }
    assert!(ws.linked_files_to_read(true).is_empty());

    // Inside its folder it reads as before.
    let mut a = in_a_window(&root);
    a.call("load_document_text", json!({"text": follows("mine.csv")}));
    a.call("run_command", json!({"command": "update"}));
    assert!(a.server.workspace.document_text().contains("3456.75"));
    std::fs::remove_dir_all(&base).unwrap();
}

/// By the tool, by a file of settings, by the window of the options and by its
/// buttons: an agent does not say where the program connects.
#[test]
fn an_agent_does_not_change_where_the_program_connects() {
    let root = std::env::temp_dir();
    let mut a = in_a_window(&root);
    let wrong = "https://example.org";
    for (setting, value) in [
        ("site_address", json!(wrong)),
        ("o_site_address", Value::Null),
        ("site_newer", json!(false)),
        ("site_news", json!(true)),
        ("own_parts_folder", json!("//example.org/parts")),
        ("blocks_folder", json!("C:/")),
        ("start_folder", json!("//example.org/x")),
    ] {
        let r = a.try_call("set_setting", json!({"setting": setting, "value": value}));
        assert!(
            r.is_error && r.text.contains("person"),
            "{setting}: {}",
            r.text
        );
    }
    let read = a.call("get_settings", json!({"query": "address site"}));
    let row = &read["settings"][0];
    assert_eq!(row["setting"], "site_address", "it may be read: {read}");
    assert_eq!(row["person_only"], true);

    let file = json!({
        kangal_core::name::key::SETTINGS: 1,
        "options": {"site_address": wrong, "site_newer": false, "undo_steps": 50},
    })
    .to_string();
    a.call("import_settings", json!({"text": file}));
    let options = |a: &Agent| a.server.workspace.options().export();
    assert!(!options(&a).contains("example.org") && !options(&a).contains("site_newer"));
    assert!(options(&a).contains("undo_steps"), "the others are taken");

    a.call("run_command", json!({"command": "options"}));
    let r = a.try_call(
        "set_field",
        json!({"key": "o_site_address", "value": wrong}),
    );
    assert!(r.text.contains("Only the person"), "{}", r.text);
    let r = a.try_call("set_field", json!({"key": "o_site_newer", "value": false}));
    assert!(r.text.contains("Only the person"), "{}", r.text);
    a.try_call(
        "set_field",
        json!({"key": "o_import", "value": file, "file_name": "a.json"}),
    );
    a.try_call("ok", json!({}));
    a.try_call("cancel", json!({}));
    assert!(!options(&a).contains("example.org"), "{}", options(&a));

    // What the person set, an agent does not take away.
    use kangal_core::options::RowValue;
    let ws = &mut a.server.workspace;
    let mut own = ws.options().clone();
    let firm = RowValue::Text("https://cad.example.com".into());
    own.set(&kangal_core::site::ADDRESS, &firm).unwrap();
    ws.change_options(own);
    let empty = json!({kangal_core::name::key::SETTINGS: 1, "options": {}}).to_string();
    a.call("import_settings", json!({"text": empty}));
    a.call("run_command", json!({"command": "options"}));
    for button in ["o_reset", "o_reset_page"] {
        a.call("set_field", json!({"key": button, "value": "press"}));
    }
    a.try_call("ok", json!({}));
    assert!(options(&a).contains("cad.example.com"), "{}", options(&a));
}
