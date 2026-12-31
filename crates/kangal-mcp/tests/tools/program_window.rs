// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window of the program and its start page by tool calls
//! (docs/design/interface-customize.md).

use super::*;
use kangal_core::interface::program_window::{ProgramWindow, WindowOrder};

#[test]
fn a_window_is_sized_where_there_is_one() {
    let mut a = Agent::new();
    let size = json!({"action": "resize", "width": 1000, "height": 700});
    let none = a.try_call("program_window", size.clone());
    assert!(none.is_error && none.text.contains("without a window"));
    let window = ProgramWindow {
        size: [1280.0, 800.0],
        maximized: true,
        screen: None,
    };
    let interface = a.server.workspace.interface_mut();
    interface.note_program_window(Some(window));
    let now = a.call("program_window", size);
    assert_eq!(now["window"]["width"], 1280.0, "until the next frame");
    let order = a.server.workspace.interface_mut().take_window_order();
    assert_eq!(order, Some(WindowOrder::Size([1000.0, 700.0])));
    a.call("program_window", json!({"action": "close_tools"}));
    assert!(a.server.workspace.interface_mut().take_close_tools());
}

#[test]
fn the_filter_of_the_tree_is_typed_and_closed() {
    let mut a = Agent::new();
    let filter = json!({"action": "filter_tree", "text": "pad"});
    assert_eq!(a.call("program_window", filter)["tree_filter"], "pad");
    let all = a.call("program_window", json!({"action": "filter_tree"}));
    assert!(all["tree_filter"].is_null());
}

#[test]
fn files_an_agent_opens_and_saves_are_on_the_list() {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    padded_rectangle(&mut a);
    a.call("save_file", json!({"path": "block.kpart"}));
    let list = a.call("recent_files", json!({}));
    assert_eq!(list["files"][0]["location"], "block.kpart");
    assert_eq!(list["out_of_reach"], 0);
    let forget = json!({"forget": "block.kpart"});
    assert_eq!(a.call("recent_files", forget.clone())["files"], json!([]));
    assert!(a.try_call("recent_files", forget).is_error);
    a.call("close_document", json!({"discard": true}));
    a.call("open_file", json!({"path": "block.kpart"}));
    let list = a.call("recent_files", json!({}));
    assert_eq!(list["files"][0]["location"], "block.kpart");
}

#[test]
fn files_outside_the_root_are_counted_and_not_named() {
    use kangal_mcp::storage::FileSystem;
    let root =
        std::env::temp_dir().join(format!("kangal-seen-{}", kangal_core::platform::new_uuid()));
    std::fs::create_dir_all(&root).unwrap();
    let storage = FileSystem::rooted(&root).unwrap();
    let mut a = Agent::with(Server::with_storage(Box::new(storage)));
    let interface = a.server.workspace.interface_mut();
    interface.note_file("/elsewhere/secret.kpart", "Secret", None);
    a.call("save_file", json!({"path": "mine.kpart"}));
    let list = a.call("recent_files", json!({}));
    assert_eq!(list["out_of_reach"], 1);
    assert!(!list.to_string().contains("ecret"), "{list}");
    // In full, so that the start page of the window finds it too.
    let place = list["files"][0]["location"].as_str().unwrap().to_owned();
    assert!(std::path::Path::new(&place).is_absolute(), "{place}");
    a.call("open_file", json!({"path": place}));
    std::fs::remove_dir_all(&root).unwrap();
}
