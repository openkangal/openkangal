// SPDX-License-Identifier: AGPL-3.0-or-later
//! The vault tools through tool calls (docs/design/vault.md, D8): the
//! document they act on, the types of their arguments, and orders whose
//! files cannot be written.

use super::*;
use kangal_mcp::storage::FileSystem;

fn with_vault() -> Agent {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    padded_rectangle(&mut a);
    a.call("vault_attach", json!({"directory": "v", "create": true}));
    a
}

fn names(reply: &Value) -> Vec<String> {
    let items = reply["items"].as_array().unwrap();
    let name = |i: &Value| i["name"].as_str().unwrap().to_owned();
    items.iter().map(name).collect()
}

#[test]
fn a_vault_tool_acts_on_the_document_it_is_given() {
    let mut a = with_vault();
    a.call("new_document", json!({}));
    let active = a.state()["document"]["document_id"].clone();
    a.call("vault_save", json!({"document": "Part1"}));
    assert_eq!(names(&a.call("vault_search", json!({}))), ["Part1"]);
    // Its item is the default one of the tools that take an item too.
    let r = a.call("vault_history", json!({"document": "Part1"}));
    assert_eq!(r["item"]["name"], "Part1");
    assert!(a.try_call("vault_history", json!({})).is_error);
    let r = a.try_call("vault_save", json!({"document": "Part77"}));
    assert!(r.is_error, "{}", r.text);
    assert_eq!(a.state()["document"]["document_id"], active);
}

#[test]
fn a_wrong_type_or_rule_is_an_error_and_not_the_default() {
    let mut a = with_vault();
    a.call("vault_save", json!({}));
    for (tool, args) in [
        (
            "vault_promote",
            json!({"item": "Part1", "with_links": "yes"}),
        ),
        ("vault_promote", json!({"item": 7})),
        ("vault_check_out", json!({"item": "Part1", "folder": ["x"]})),
        ("vault_open", json!({"item": "Part1", "rule": "newest"})),
        ("vault_attach", json!({"directory": "w", "create": 1})),
    ] {
        let r = a.try_call(tool, args.clone());
        assert!(r.is_error, "{tool} {args}: {}", r.text);
    }
    let r = a.call("vault_history", json!({"item": "Part1"}));
    assert_eq!(r["item"]["state"], "in_work");
    assert_eq!(r["item"]["checked_out_by"], Value::Null);
}

/// On a real folder: a working copy that may not be written is refused before
/// the item is locked, and the default folder is made with the first one.
#[test]
fn an_order_whose_files_cannot_be_written_locks_nothing() {
    let root = std::env::temp_dir().join(format!(
        "openkangal-vault-tools-{}",
        kangal_core::platform::new_uuid()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let files = FileSystem::rooted(&root).unwrap();
    let mut a = Agent::with(Server::with_storage(Box::new(files)));
    padded_rectangle(&mut a);
    a.call("vault_attach", json!({"directory": "v", "create": true}));
    let out = json!({"folder": "../elsewhere"});
    assert!(a.try_call("vault_save", out.clone()).is_error);
    assert!(names(&a.call("vault_search", json!({}))).is_empty());
    a.call("vault_save", json!({}));

    let r = a.try_call(
        "vault_check_out",
        json!({"item": "Part1", "folder": "../x"}),
    );
    assert!(
        r.is_error && r.text.contains("only reaches files"),
        "{}",
        r.text
    );
    let locks = |root: &std::path::Path| {
        std::fs::read_dir(root.join("v").join("locks")).map_or(0, Iterator::count)
    };
    assert_eq!(locks(&root), 0);
    a.call("vault_check_out", json!({"item": "Part1"}));
    assert_eq!(locks(&root), 1);
    assert!(root.join("v/work/Part1.kpart").is_file());
    let _ = std::fs::remove_dir_all(&root);
}

/// The dialog as the tools: the folder it proposes is made, and one that
/// cannot be used stops the step before the vault takes the document.
#[test]
fn the_dialog_makes_the_folder_it_proposes() {
    let root = std::env::temp_dir().join(format!(
        "openkangal-vault-dialog-{}",
        kangal_core::platform::new_uuid()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let files = FileSystem::rooted(&root).unwrap();
    let mut a = Agent::with(Server::with_storage(Box::new(files)));
    padded_rectangle(&mut a);
    a.call("vault_attach", json!({"directory": "v", "create": true}));

    a.call("run_command", json!({"command": "vault_save"}));
    a.call("set_field", json!({"key": "f_vd_folder", "value": "../x"}));
    let r = a.try_call("ok", json!({}));
    assert!(
        r.is_error && r.text.contains("only reaches files"),
        "{}",
        r.text
    );
    assert!(names(&a.call("vault_search", json!({}))).is_empty());

    a.call("run_command", json!({"command": "vault_save"}));
    a.call("ok", json!({}));
    assert_eq!(names(&a.call("vault_search", json!({}))), ["Part1"]);
    assert!(root.join("v/work/Part1.kpart").is_file());
    let _ = std::fs::remove_dir_all(&root);
}
