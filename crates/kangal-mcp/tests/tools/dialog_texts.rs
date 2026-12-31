// SPDX-License-Identifier: AGPL-3.0-or-later
//! No dialog of any command of any workbench shows the key of a text in the
//! place of the text: neither in its title nor in a row, a choice or a note.

use super::analysis::{bar, ok, run, static_case};
use super::*;
use std::collections::BTreeSet;

/// Members of an answer that name things for programs, not for people.
const NAMES: [&str; 15] = [
    "id",
    "kind",
    "key",
    "keys",
    "command",
    "type",
    "signs",
    "unit",
    "workbench",
    "ribbon_tab",
    "active_command",
    "sticky_command",
    "parked_command",
    "active_box",
    "empty_boxes",
];

/// Is `text` written as keys are, `ana_compute_title`?
fn is_key(text: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    text.contains('_') && text.chars().all(plain) && text.starts_with(|c: char| c.is_alphabetic())
}

/// The keys shown in `v`, each with the member it stands in.
fn keys_in(v: &Value, of: &str, found: &mut Vec<String>) {
    match v {
        Value::String(s) if is_key(s) => found.push(format!("{of}: {s}")),
        Value::Array(all) => all.iter().for_each(|v| keys_in(v, of, found)),
        Value::Object(all) => {
            for (name, v) in all {
                if !NAMES.contains(&name.as_str()) {
                    keys_in(v, name, found);
                }
            }
        }
        _ => {}
    }
}

fn product(a: &mut Agent) {
    bar(a);
    a.call("new_document", json!({"kind": "product"}));
    let bar = json!({"paths": ["asm/Bar.kpart"]});
    a.call("insert_components", bar);
}

fn drawing(a: &mut Agent) {
    bar(a);
    a.call("new_document", json!({"kind": "drawing"}));
    ok(a);
    run(a, "drw_front_view");
    ok(a);
}

fn analysis(a: &mut Agent) {
    bar(a);
    a.call("new_document", json!({"kind": "analysis"}));
    if !a.state()["active_command"].is_null() {
        ok(a);
    }
    static_case(a);
}

fn graph(a: &mut Agent) {
    analysis(a);
    a.call("new_document", json!({"kind": "graph"}));
}

#[test]
fn no_dialog_shows_the_key_of_a_text() {
    type Setup = fn(&mut Agent);
    let setups: [(&str, Setup); 7] = [
        ("new part", |_| {}),
        ("part", |a| padded_rectangle(a)),
        ("in the sketcher", |a| {
            padded_rectangle(a);
            a.call("activate", json!({"feature": "Sketch.1"}));
        }),
        ("product", product),
        ("drawing", drawing),
        ("analysis", analysis),
        ("graph", graph),
    ];
    // The commands whose dialog was looked at: once is enough for each.
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut wrong = Vec::new();
    for (name, setup) in setups {
        let fresh = || {
            let storage = Box::new(MemoryStorage::default());
            let mut a = Agent::with(Server::with_storage(storage));
            setup(&mut a);
            a
        };
        let list = fresh().call("list_commands", json!({"full": true}));
        let rows = list["commands"].as_array().unwrap();
        let on: BTreeSet<&str> = rows
            .iter()
            .filter(|c| c["enabled"] == true)
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        for c in commands() {
            if seen.contains(c.id) || !on.contains(c.id) {
                continue;
            }
            let mut a = fresh();
            let r = a.try_call("run_command", json!({"command": c.id}));
            if !r.value["dialog"].is_null() {
                assert_eq!(r.value["dialog"]["command"], r.value["active_command"]);
                seen.insert(c.id);
            }
            let mut found = Vec::new();
            keys_in(&r.value, "", &mut found);
            wrong.extend(found.iter().map(|f| format!("{name}, {}: {f}", c.id)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    println!("{} dialogs", seen.len());
    // One of each kind of document, so that a setup that no longer opens
    // any is seen.
    for id in ["pad", "drw_front_view", "ana_compute", "ana_mesh"] {
        assert!(seen.contains(id), "no dialog of {id} was opened");
    }
}

#[test]
fn the_window_of_compute_has_its_name() {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    analysis(&mut a);
    let r = a.call("run_command", json!({"command": "ana_compute"}));
    assert_eq!(r["dialog"]["title"], "Compute", "{r}");
}
