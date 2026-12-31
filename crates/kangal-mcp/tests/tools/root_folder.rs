// SPDX-License-Identifier: AGPL-3.0-or-later
//! A server that keeps to a folder (docs/design/mcp.md, "Security"): a
//! document handed over as text comes from there or from nowhere.

use super::*;
use kangal_mcp::storage::FileSystem;

#[test]
fn a_text_comes_from_no_place_outside_the_root() {
    let base =
        std::env::temp_dir().join(format!("kangal-from-{}", kangal_core::platform::new_uuid()));
    let root = base.join("root");
    std::fs::create_dir_all(&root).unwrap();
    let server = || Server::with_storage(Box::new(FileSystem::rooted(&root).unwrap()));
    let mut a = Agent::with(server());
    padded_rectangle(&mut a);
    let text = a.try_call("get_document_text", json!({})).text;
    let from = |place: &str| json!({"text": text, "location": place});
    let outside = base.join("Blade.kpart");
    for place in [outside.to_str().unwrap(), "../Blade.kpart", ""] {
        let mut b = Agent::with(server());
        let r = b.try_call("load_document_text", from(place));
        assert!(r.is_error, "{place}: {}", r.text);
        assert!(r.text.contains("root folder") || r.text.contains("files inside"));
        assert_eq!(
            b.call("list_documents", json!({}))["documents"][0]["location"],
            Value::Null
        );
    }
    let inside = root.join("Blade.kpart");
    for place in [inside.to_str().unwrap(), "Pin.kpart"] {
        let mut b = Agent::with(server());
        b.call("load_document_text", from(place));
        let open = b.call("list_documents", json!({}))["documents"].clone();
        let locations = open.as_array().unwrap().iter().map(|d| &d["location"]);
        assert!(locations.into_iter().any(|l| l == place), "{open}");
    }
    std::fs::remove_dir_all(&base).unwrap();
}

/// A file that can only be read opens as one: its document refuses edits.
#[test]
fn a_file_that_can_only_be_read_opens_so() {
    let root =
        std::env::temp_dir().join(format!("kangal-only-{}", kangal_core::platform::new_uuid()));
    std::fs::create_dir_all(&root).unwrap();
    let mut a = Agent::with(Server::with_storage(Box::new(
        FileSystem::rooted(&root).unwrap(),
    )));
    padded_rectangle(&mut a);
    a.call("save_file", json!({"path": "Plate.kpart"}));
    let file = root.join("Plate.kpart");
    let mut rights = std::fs::metadata(&file).unwrap().permissions();
    let free = rights.clone();
    rights.set_readonly(true);
    std::fs::set_permissions(&file, rights).unwrap();
    let mut b = Agent::with(Server::with_storage(Box::new(
        FileSystem::rooted(&root).unwrap(),
    )));
    b.call("open_file", json!({"path": "Plate.kpart"}));
    let refused = b.try_call("run_command", json!({"command": "sketch"}));
    assert!(refused.is_error, "{}", refused.text);
    std::fs::set_permissions(&file, free).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
}
