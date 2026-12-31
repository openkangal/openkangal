// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ready graphs and the files of catalogues by tool calls
//! (docs/design/artisan-core.md §16, docs/design/market-items.md).

use super::*;

#[test]
fn a_ready_graph_opens_with_its_body() {
    let mut a = Agent::new();
    let list = a.call("ready_graphs", json!({}));
    let graphs = list["graphs"].as_array().unwrap();
    assert!(graphs.iter().any(|g| g["key"] == "flange"), "{list}");
    let made = a.call("ready_graphs", json!({"open": "flange"}));
    assert!(made.to_string().contains("added Artisan.1"), "{made}");
    assert!(a.volume() > 0.0);
    let none = a.try_call("ready_graphs", json!({"open": "none"}));
    assert!(none.is_error);
}

#[test]
fn a_catalogue_is_filled_from_a_file_and_read_again() {
    let files = SharedStorage::default();
    let table = |text: &str| {
        let text = text.as_bytes().to_vec();
        files.0.borrow_mut().insert("screws.csv".into(), text);
    };
    table("Name,Length\nA,10\nB,20\n");
    let mut a = Agent::with(Server::with_storage(Box::new(files.clone())));
    a.call("artisan_create", json!({}));
    let add = json!({"edit": "add_node", "type": "item.catalogue@1", "at": [0, 0]});
    let add = json!({"feature": "Artisan.1", "edits": [add]});
    a.call("artisan_edit", add);
    let with = |more: Value| {
        let mut args = json!({"feature": "Artisan.1", "node": 1});
        for (key, v) in more.as_object().unwrap() {
            args[key] = v.clone();
        }
        args
    };
    let fill = json!({"action": "fill", "path": "screws.csv"});
    a.call("catalogue_file", with(fill));
    table("Name,Length\nA,10\nB,20\nC,30\n");
    a.call("catalogue_file", with(json!({"action": "read_again"})));
    let save = json!({"action": "save", "path": "out.csv"});
    a.call("catalogue_file", with(save));
    let out = files.0.borrow().get("out.csv").cloned().unwrap();
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains('C') && out.contains("30"), "{out}");
    // The file is gone: the call fails and says so.
    files.0.borrow_mut().remove("screws.csv");
    let gone = with(json!({"action": "read_again"}));
    assert!(a.try_call("catalogue_file", gone).is_error);
    let both = json!({"action": "fill", "path": "x", "text": "y"});
    assert!(a.try_call("catalogue_file", with(both)).is_error);
}
