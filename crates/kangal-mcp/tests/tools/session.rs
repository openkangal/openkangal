// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files, export, documents and recovery records.

use super::*;
use kangal_mcp::storage::FileSystem;

#[test]
fn files_and_the_save_question() {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    padded_rectangle(&mut a);
    // Save without a location: refused with a hint.
    let r = a.call("save_file", json!({}));
    assert!(
        r["notes"][0]
            .as_str()
            .unwrap()
            .contains("save_file with a path"),
        "{r}"
    );
    let r = a.call("save_file", json!({"path": "parts/block.kpart"}));
    assert_eq!(r["notes"][0], "saved parts/block.kpart");
    let state = a.state();
    assert_eq!(state["document"]["name"], "block");
    assert_eq!(state["document"]["modified"], false);

    // Change it, then New: another document, nothing asked (D1).
    a.call("activate", json!({"feature": "Pad.1"}));
    a.call("set_field", json!({"key": "f_length", "value": 5}));
    a.call("ok", json!({}));
    let r = a.call("run_command", json!({"command": "new"}));
    assert!(r["question"].is_null(), "{r}");
    assert_eq!(r["document"], 2, "{r}");
    assert_eq!(a.state()["solids"], json!([]));

    // Opening the file that is open already activates it.
    let r = a.call("open_file", json!({"path": "parts/block.kpart"}));
    assert_eq!(r["document"], 1, "{r}");
    assert!(close(a.volume(), 4000.0), "the modified one, not the file");

    // Close on the modified document: the save question; yes saves where
    // it came from, then closes it.
    let r = a.call("run_command", json!({"command": "close"}));
    assert!(r["question"].as_str().unwrap().contains("save"), "{r}");
    let r = a.call("answer", json!({"reply": "yes"}));
    assert_eq!(r["notes"][0], "saved parts/block.kpart", "{r}");
    assert_eq!(r["document"], 2, "{r}");
    let r = a.call("open_file", json!({"path": "parts/block.kpart"}));
    assert_eq!(r["document"], 3, "{r}");
    assert!(close(a.volume(), 4000.0));

    // A missing file: the program's notice.
    let r = a.try_call("open_file", json!({"path": "nope.kpart"}));
    assert!(r.is_error, "{}", r.text);
    assert!(r.value["notes"][0]
        .as_str()
        .unwrap()
        .contains("no such file"));
    // Not only as a note: the call failed, and says so where failures stand.
    let failed = |r: &Reply| r.value["failed"].as_str().unwrap_or_default().to_owned();
    assert!(failed(&r).contains("no such file"), "{}", r.text);
    assert_eq!(
        a.state()["document"]["name"],
        "block",
        "still the one before"
    );

    // One that is no document fails each time, not only the first.
    for _ in 0..2 {
        let r = a.try_call("load_document_text", json!({"text": "no document"}));
        assert!(r.is_error, "{}", r.text);
        assert!(failed(&r).contains("was not opened"), "{}", r.text);
    }

    // The Open command alone has nowhere to read from.
    a.call("dismiss_notice", json!({}));
    let r = a.call("run_command", json!({"command": "open"}));
    assert!(r["notes"][0].as_str().unwrap().contains("open_file"), "{r}");
}

/// T11-n: a reply after New, Close and Open names the documents that took
/// part, in one line, and no new part's name that was not involved.
#[test]
fn a_document_switch_is_described_by_the_documents_involved() {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    padded_rectangle(&mut a);
    a.call("save_file", json!({"path": "parts/fanhub.kpart"}));
    let r = a.call("new_document", json!({}));
    assert_eq!(
        r["changes"][0], "active document: fanhub (1) -> Part2 (2)",
        "{r}"
    );
    let r = a.call("close_document", json!({"document": 1}));
    let changes = r["changes"].to_string();
    assert!(!changes.contains("Part1"), "{r}");
    let r = a.call("open_file", json!({"path": "parts/fanhub.kpart"}));
    let changes: Vec<String> = r["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        changes[0], "active document: Part2 (2) -> fanhub (3)",
        "{r}"
    );
    assert!(
        !changes.iter().any(|c| c.starts_with("document:")),
        "the switch is said once: {r}"
    );
    assert!(!r["changes"].to_string().contains("Part1"), "{r}");
    assert!(
        changes.iter().any(|c| c.starts_with("added feature Pad.1")),
        "what the opened document has: {r}"
    );
}

/// Two agents on one file (docs/design/workspace.md, "Saving over somebody
/// else's change").
#[test]
fn a_file_changed_by_another_agent_is_not_written_over_in_silence() {
    let files = SharedStorage::default();
    let path = json!({"path": "parts/block.kpart"});
    let mut a = Agent::with(Server::with_storage(Box::new(files.clone())));
    padded_rectangle(&mut a);
    a.call("save_file", path.clone());
    let mut b = Agent::with(Server::with_storage(Box::new(files.clone())));
    b.call("open_file", path.clone());
    let length = |agent: &mut Agent, value: i32| {
        agent.call("activate", json!({"feature": "Pad.1"}));
        agent.call("set_field", json!({"key": "f_length", "value": value}));
        agent.call("ok", json!({}));
    };
    length(&mut a, 5);
    a.call("save_file", path.clone());
    let theirs = files.0.borrow()["parts/block.kpart"].clone();

    length(&mut b, 7);
    let r = b.try_call("save_file", path.clone());
    assert!(r.is_error, "{}", r.text);
    let failed = r.value["failed"].as_str().unwrap();
    assert!(failed.contains("was not saved"), "{failed}");
    assert!(failed.contains("changed by somebody else"), "{failed}");
    let question = r.value["question"].as_str().unwrap();
    assert!(question.contains("other_name / open_theirs"), "{question}");
    assert_eq!(files.0.borrow()["parts/block.kpart"], theirs);

    // Only the answers it takes, and another name needs one.
    assert!(b.try_call("answer", json!({"reply": "no"})).is_error);
    let r = b.try_call("answer", json!({"reply": "other_name"}));
    assert!(r.is_error, "{}", r.text);
    let mine = json!({"reply": "other_name", "path": "parts/mine.kpart"});
    let r = b.call("answer", mine);
    assert_eq!(r["notes"][0], "saved parts/mine.kpart", "{r}");
    assert_eq!(files.0.borrow()["parts/block.kpart"], theirs);

    // A path that is another file's is written over only when the call says
    // so, and then it is told.
    let r = b.try_call("save_file", path);
    assert!(r.is_error, "{}", r.text);
    assert!(r.text.contains("overwrite"), "{}", r.text);
    assert_eq!(files.0.borrow()["parts/block.kpart"], theirs);
    let over = json!({"path": "parts/block.kpart", "overwrite": true});
    let r = b.call("save_file", over);
    let said = r["notes"][0].as_str().unwrap();
    assert!(said.contains("over the file that was there"), "{r}");
}

#[test]
fn an_agent_exports_a_pad_to_every_format() {
    let files = SharedStorage::default();
    let mut a = Agent::with(Server::with_storage(Box::new(files.clone())));
    padded_rectangle(&mut a);

    // Binary STL from the extension: a box is 12 triangles.
    let r = a.call("export_file", json!({"path": "out/block.stl"}));
    assert_eq!(r["notes"][0], "exported out/block.stl (684 bytes)", "{r}");
    let stl = files.0.borrow()["out/block.stl"].clone();
    assert_eq!(&stl[80..84], &12u32.to_le_bytes());
    assert_eq!(
        a.state()["active_command"],
        Value::Null,
        "the dialog closed"
    );

    // The other formats, a body by name and a finer tolerance.
    for (path, format, marker) in [
        ("b.stl", "stl_ascii", "solid PartBody"),
        ("b.obj", "obj", "o PartBody"),
    ] {
        a.call(
            "export_file",
            json!({"path": path, "format": format, "body": "Pad.1", "linear_tolerance": 0.001}),
        );
        let text = String::from_utf8(files.0.borrow()[path].clone()).unwrap();
        assert!(text.contains(marker), "{path}: {text}");
    }
    a.call("export_file", json!({"path": "b.3mf"}));
    assert_eq!(&files.0.borrow()["b.3mf"][..4], b"PK\x03\x04");
    // IGES: 80-column records, the first one of the start section.
    a.call(
        "export_file",
        json!({"path": "b.igs", "format": "iges_brep"}),
    );
    assert_eq!(files.0.borrow()["b.igs"][72], b'S');
    // STEP from the extension (AP214) and AP242 by name.
    a.call("export_file", json!({"path": "b.step"}));
    let step = String::from_utf8(files.0.borrow()["b.step"].clone()).unwrap();
    assert!(step.starts_with("ISO-10303-21;"), "{step}");
    assert!(step.contains("AUTOMOTIVE_DESIGN") && step.contains("MANIFOLD_SOLID_BREP("));
    a.call(
        "export_file",
        json!({"path": "b242.stp", "format": "step_ap242"}),
    );
    let step = String::from_utf8(files.0.borrow()["b242.stp"].clone()).unwrap();
    assert!(step.contains("AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF"));

    // Refusals: unknown extension, unknown format, not a body.
    for args in [
        json!({"path": "x.dwg"}),
        json!({"path": "x.stl", "format": "dxf"}),
        json!({"path": "x.stl", "body": "Sketch.1"}),
        json!({}),
    ] {
        assert!(a.try_call("export_file", args.clone()).is_error, "{args}");
    }
    assert_eq!(a.state()["active_command"], Value::Null);

    // No path: the file comes back as base64 in the notes.
    let r = a.call("export_file", json!({"format": "obj"}));
    assert!(r["notes"][0].as_str().unwrap().contains("base64: "), "{r}");
}

// ---- several documents (D1, docs/design/workspace.md) ---------------------------

#[test]
fn documents_are_listed_activated_and_closed() {
    let mut a = Agent::new();
    let r = a.call("list_documents", json!({}));
    assert_eq!(r["documents"].as_array().unwrap().len(), 1);
    assert_eq!(r["documents"][0]["id"], 1);
    assert_eq!(r["documents"][0]["name"], "Part1");
    assert_eq!(r["documents"][0]["kind"], "part");
    assert_eq!(r["documents"][0]["active"], true);
    assert_eq!(r["active"], 1);
    padded_rectangle(&mut a);
    let r = a.call("new_document", json!({}));
    assert_eq!(r["document"], 2, "{r}");
    assert_eq!(
        r["changes"][0], "active document: Part1 (1) -> Part2 (2)",
        "{r}"
    );
    let state = a.state();
    assert_eq!(state["document"]["document_id"], 2);
    assert_eq!(state["documents"].as_array().unwrap().len(), 2);
    assert_eq!(state["solids"], json!([]));
    // Activate by name; then by id.
    a.call("activate_document", json!({"document": "Part1"}));
    assert!(close(a.volume(), 16000.0));
    a.call("activate_document", json!({"document": 2}));
    let r = a.try_call("activate_document", json!({"document": 7}));
    assert!(
        r.is_error && r.text.contains("no open document"),
        "{}",
        r.text
    );
    // A modified document is refused without discard.
    let r = a.try_call("close_document", json!({"document": 1}));
    assert!(r.is_error, "{}", r.text);
    assert!(
        r.value["failed"].as_str().unwrap().contains("unsaved"),
        "{}",
        r.text
    );
    let r = a.call("close_document", json!({"document": 1, "discard": true}));
    assert_eq!(r["notes"][0], "closed document 1 (Part1)", "{r}");
    let r = a.call("list_documents", json!({}));
    assert_eq!(r["documents"].as_array().unwrap().len(), 1);
    // The last one: no document; tools that need one say so.
    a.call("close_document", json!({}));
    let r = a.call("list_documents", json!({}));
    assert_eq!(r["documents"], json!([]));
    assert_eq!(r["active"], Value::Null);
    let r = a.try_call("click_feature", json!({"feature": "xy plane"}));
    assert!(
        r.is_error && r.text.contains("no document is open"),
        "{}",
        r.text
    );
    let r = a.try_call("run_command", json!({"command": "sketch"}));
    assert!(r.is_error, "{}", r.text);
    // New works there; ids are not reused.
    let r = a.call("run_command", json!({"command": "new"}));
    assert_eq!(r["document"], 3, "{r}");
}

#[test]
fn the_document_argument_runs_a_call_on_another_document() {
    let mut a = Agent::new();
    a.call("new_document", json!({}));
    // Build in Part1 while Part2 stays active.
    let r = a.call("run_command", json!({"command": "sketch", "document": 1}));
    assert_eq!(r["prompt"], "Select a plane or a planar face");
    a.call(
        "click_feature",
        json!({"feature": "xy plane", "document": "Part1"}),
    );
    a.call(
        "run_command",
        json!({"command": "rectangle", "document": 1}),
    );
    a.call("sketch_point", json!({"x": 0, "y": 0, "document": 1}));
    a.call("sketch_point", json!({"x": 10, "y": 10, "document": 1}));
    a.call(
        "run_command",
        json!({"command": "exit_sketch", "document": 1}),
    );
    a.call("run_command", json!({"command": "pad", "document": 1}));
    a.call("ok", json!({"document": 1}));
    let state = a.state();
    assert_eq!(state["document"]["document_id"], 2, "Part2 is still active");
    assert_eq!(state["solids"], json!([]));
    assert_eq!(state["workbench"], "part_design");
    let one = a.call("get_state", json!({"document": 1}));
    assert_eq!(one["document"]["name"], "Part1");
    assert!(close(one["solids"][0]["volume"].as_f64().unwrap(), 2000.0));
    // Copy in Part1, paste in Part2 (the clipboard is shared).
    a.call("click_feature", json!({"feature": "Pad.1", "document": 1}));
    a.call("run_command", json!({"command": "copy", "document": 1}));
    a.call("run_command", json!({"command": "paste"}));
    assert!(close(a.volume(), 2000.0));
    // Each document has its own journal.
    let j1 = a.try_call("get_journal", json!({"document": 1})).text;
    let j2 = a.try_call("get_journal", json!({})).text;
    assert!(j1.contains("\"rectangle\""), "{j1}");
    assert!(
        !j2.contains("\"rectangle\"") && j2.contains("\"paste\""),
        "{j2}"
    );
    // A workspace tool takes no document; an unknown one is refused.
    let r = a.try_call("set_language", json!({"language": "en", "document": 1}));
    assert!(r.is_error, "{}", r.text);
    let r = a.try_call("get_state", json!({"document": "Part9"}));
    assert!(r.is_error, "{}", r.text);
    // Every tool that addresses a document lists the argument.
    a.server.handler.list_all();
    let tools = a.rpc("tools/list", json!({}));
    for t in tools["result"]["tools"].as_array().unwrap() {
        let name = t["name"].as_str().unwrap();
        let has = !t["inputSchema"]["properties"]["document"].is_null();
        let expected = !matches!(
            name,
            "abilities"
                | "tool_sets"
                | "call_tool"
                | "read_more"
                | "stop_calls"
                | "running_work"
                | "messages"
                | "list_documents"
                | "list_recovery"
                | "answer_recovery"
                | "recover_document"
                | "discard_recovery"
                | "new_document"
                | "open_file"
                | "load_document_text"
                | "get_format_spec"
                | "get_tool_help"
                | "set_language"
                | "get_shortcuts"
                | "set_shortcut"
                | "clear_shortcut"
                | "reset_shortcuts"
                | "export_shortcuts"
                | "import_shortcuts"
                | "get_settings"
                | "set_setting"
                | "export_settings"
                | "import_settings"
                | "set_ribbon_pin"
                | "set_ribbon_visibility"
                | "set_toolbar_layout"
                | "interface_settings"
                | "customize_layout"
                | "program_window"
                | "recent_files"
                | "plugins"
                | "vault_attach"
                | "vault_status"
                | "vault_search"
                | "vault_open"
                | "vault_baselines"
                | "vault_open_baseline"
                | "vault_changes"
                | "vault_request_change"
                | "vault_move_change"
                | "vault_verify"
        );
        assert_eq!(has, expected, "{name}");
    }
}

// ---- recovery after a crash (docs/design/recovery.md) -----------------------------

#[test]
fn recovery_records_are_listed_recovered_and_discarded() {
    use kangal_core::recovery::MemoryRecoveryStore;
    let store = MemoryRecoveryStore::default();
    // The run that "crashes": it writes records as it goes and never finishes.
    let mut first = Agent::with(Server::new().with_recovery(Box::new(store.clone())));
    padded_rectangle(&mut first);
    let volume = first.volume();
    assert_eq!(store.0.borrow().len(), 1);
    // Its own records are not pending for itself.
    let r = first.call("list_recovery", json!({}));
    assert_eq!(r["records"], json!([]));
    assert_eq!(r["enabled"], true);

    // The next run finds it.
    let mut a = Agent::with(Server::new().with_recovery(Box::new(store.clone())));
    let r = a.call("list_recovery", json!({}));
    let records = r["records"].as_array().unwrap();
    assert_eq!(records.len(), 1, "{r}");
    assert_eq!(records[0]["name"], "Part1");
    assert_eq!(records[0]["new_part"], true);
    assert_eq!(records[0]["damaged"], false);
    assert!(records[0]["steps"].as_u64().unwrap() >= 8);
    let key = records[0]["key"].as_str().unwrap().to_owned();

    let r = a.call("recover_document", json!({"key": key}));
    assert_eq!(r["document"], 2, "{r}");
    assert!(
        r["notes"][0]
            .as_str()
            .unwrap()
            .contains("recovered document 2"),
        "{r}"
    );
    assert!(close(a.volume(), volume), "the same solid comes back");
    let docs = a.call("list_documents", json!({}));
    assert_eq!(docs["documents"][1]["modified"], true, "{docs}");
    // Taken over: no longer pending, and still stored for a second crash.
    assert_eq!(a.call("list_recovery", json!({}))["records"], json!([]));
    assert_eq!(store.0.borrow().len(), 1);

    // An unknown key is an error; discarding removes a record.
    let r = a.try_call("recover_document", json!({"key": "nope"}));
    assert!(
        r.is_error && r.text.contains("no recovery record"),
        "{}",
        r.text
    );
    let r = a.try_call("discard_recovery", json!({"key": "nope"}));
    assert!(r.is_error, "{}", r.text);
    let mut b = Agent::with(Server::new().with_recovery(Box::new(store.clone())));
    let key = b.call("list_recovery", json!({}))["records"][0]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = b.call("discard_recovery", json!({"key": key}));
    assert_eq!(r["discarded"], key);
    assert_eq!(b.call("list_recovery", json!({}))["records"], json!([]));
    assert!(store.0.borrow().is_empty());
}

#[test]
fn a_server_without_recovery_says_so_and_the_option_off_writes_nothing() {
    use kangal_core::recovery::MemoryRecoveryStore;
    let mut a = Agent::new();
    let r = a.try_call("list_recovery", json!({}));
    assert!(
        r.is_error && r.text.contains("no recovery data"),
        "{}",
        r.text
    );

    let store = MemoryRecoveryStore::default();
    let mut a = Agent::with(Server::new().with_recovery(Box::new(store.clone())));
    a.server.workspace.cx.options.recovery = false;
    padded_rectangle(&mut a);
    assert!(store.0.borrow().is_empty());
    // A normal end removes the records of this run.
    a.server.workspace.cx.options.recovery = true;
    a.call("get_state", json!({}));
    assert_eq!(store.0.borrow().len(), 1);
    a.server.finish();
    assert!(store.0.borrow().is_empty());
}

/// A file outside the root folder: the call fails, and the document in front
/// is the one before.
#[test]
fn a_file_outside_the_root_folder_is_a_failure() {
    let dir = std::env::temp_dir().join(format!("kangal_outside_{}", std::process::id()));
    let root = dir.join("root");
    std::fs::create_dir_all(&root).unwrap();
    let outside = dir.join("far.kpart");
    std::fs::write(&outside, "{}").unwrap();
    let files = FileSystem::rooted(&root).unwrap();
    let mut a = Agent::with(Server::with_storage(Box::new(files)));
    padded_rectangle(&mut a);
    let before = a.state()["document"].clone();
    let r = a.try_call("open_file", json!({"path": outside.to_str().unwrap()}));
    assert!(r.is_error, "{}", r.text);
    let failed = r.value["failed"].as_str().unwrap_or_default();
    assert!(failed.contains("outside the root folder"), "{}", r.text);
    assert_eq!(a.state()["document"], before);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// What an agent writes to a path stands there only once unless it says so,
/// in every tool alike; a file another version made stays in any case.
#[test]
fn a_file_that_is_there_needs_the_word_of_the_agent() {
    let newer = r#"{"format": "kpart", "version": 99, "written_by": {"version": "9.8.7"}}"#;
    let mut files = MemoryStorage::default();
    files.files.insert("newer.kpart".into(), newer.into());
    files.files.insert("notes.stl".into(), "notes".into());
    let mut a = Agent::with(Server::with_storage(Box::new(files)));
    padded_rectangle(&mut a);
    a.call("save_file", json!({"path": "own.kpart"}));
    // Its own file, named or not.
    a.call("save_file", json!({"path": "own.kpart"}));
    a.call("save_file", json!({}));
    for (tool, path) in [
        ("export_file", "notes.stl"),
        ("save_file", "notes.stl"),
        ("save_file", "newer.kpart"),
        ("render_shaded", "notes.stl"),
        ("save_bug_report", "notes.stl"),
    ] {
        let r = a.try_call(tool, json!({"path": path}));
        assert!(r.is_error, "{tool} {path}: {}", r.text);
        assert!(r.text.contains("overwrite"), "{tool} {path}: {}", r.text);
    }
    a.call(
        "export_file",
        json!({"path": "notes.stl", "overwrite": true}),
    );
    let over = json!({"path": "newer.kpart", "overwrite": true});
    let r = a.try_call("save_file", over);
    assert!(r.is_error, "{}", r.text);
    assert!(r.text.contains("OpenKangal 9.8.7"), "{}", r.text);
    let r = a.try_call("open_file", json!({"path": "newer.kpart"}));
    assert!(
        r.is_error && r.text.contains("OpenKangal 9.8.7"),
        "{}",
        r.text
    );
    let r = a.try_call("export_file", json!({"path": "b.stl", "overwrite": "yes"}));
    assert!(r.is_error, "{}", r.text);
}
