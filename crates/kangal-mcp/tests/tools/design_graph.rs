// SPDX-License-Identifier: AGPL-3.0-or-later
//! An agent lets a design graph find the thickness of a bar by tool calls
//! alone (docs/design/design-loop.md).

use super::analysis::{bar, click_face, ok, run, set, static_case};
use super::*;

/// The graph of a clamped bar pushed down at its end with 100 N.
fn graph_of_bar(a: &mut Agent) {
    bar(a);
    graph_of_open_bar(a);
}

fn graph_of_open_bar(a: &mut Agent) {
    a.call("new_document", json!({"kind": "analysis"}));
    if !a.state()["active_command"].is_null() {
        ok(a);
    }
    static_case(a);
    let solid = a.state()["solids"][0]["feature"].clone();
    let solid = solid.as_str().unwrap().to_owned();
    run(a, "ana_mesh");
    set(a, "f_ana_size", json!(6));
    ok(a);
    run(a, "ana_clamp");
    click_face(a, &solid, [-1.0, 0.0, 0.0]);
    ok(a);
    run(a, "ana_force");
    click_face(a, &solid, [1.0, 0.0, 0.0]);
    set(a, "f_ana_force_z", json!(-100));
    ok(a);
    a.call("new_document", json!({"kind": "graph"}));
}

fn read(a: &mut Agent) -> Value {
    a.call("graph_read", json!({}))
}

/// The first dimension that is 10 mm high, for the variable of the example.
fn choose_height(a: &mut Agent) {
    let seen = read(a);
    let is_height = |d: &&Value| d["value"] == 10.0 && d["name"].as_str().unwrap().contains("Pad");
    let height = seen["dimensions"].as_array().unwrap().iter();
    let height = height.clone().find(is_height).expect("the height")["name"].clone();
    let nodes = seen["graph"]["graph"]["nodes"].as_array().unwrap().iter();
    let is_variable = |n: &&Value| n.to_string().contains("variable");
    let variable = nodes.clone().find(is_variable).unwrap()["id"].clone();
    let edit = json!({"edit": "set_option", "node": variable, "name": "of",
                      "value": {"Text": height}});
    a.call("graph_edit", json!({"edits": [edit]}));
}

fn close_all(a: &mut Agent) {
    let all = a.call("list_documents", json!({}))["documents"].clone();
    for d in all.as_array().unwrap().iter().rev() {
        let one = json!({"document": d["id"], "discard": true});
        // Some go with the one that showed them.
        let _ = a.try_call("close_document", one);
    }
}

/// A design graph gives a part another height; saved and closed, the
/// product beside it opens with the part as it is now.
#[test]
fn a_product_opens_with_the_part_a_design_graph_changed() {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    bar(&mut a);
    a.call("new_document", json!({"kind": "product"}));
    a.call("insert_components", json!({"paths": ["asm/Bar.kpart"]}));
    a.call("save_file", json!({"path": "asm/Top.kproduct"}));
    let volume = |a: &mut Agent| a.state()["solids"][0]["volume"].as_f64().unwrap();
    let before = volume(&mut a);
    close_all(&mut a);

    a.call("open_file", json!({"path": "asm/Bar.kpart"}));
    graph_of_open_bar(&mut a);
    run(&mut a, "graph_example");
    choose_height(&mut a);
    let name = |a: &mut Agent, kind: &str| {
        let all = a.call("list_documents", json!({}))["documents"].clone();
        let mut all = all.as_array().unwrap().iter();
        all.find(|d| d["kind"] == kind)
            .unwrap_or_else(|| panic!("no {kind}"))["id"]
            .clone()
    };
    a.call("save_file", json!({"path": "asm/Thinner.kgraph"}));
    let analysis = name(&mut a, "analysis");
    a.call("activate_document", json!({"document": analysis}));
    a.call("save_file", json!({"path": "asm/Load.kanalysis"}));
    let graph = name(&mut a, "graph");
    a.call("activate_document", json!({"document": graph}));
    a.call("save_file", json!({}));
    close_all(&mut a);

    // The graph loads its analysis, and that the part.
    a.call("open_file", json!({"path": "asm/Thinner.kgraph"}));
    run(&mut a, "graph_run");
    assert_eq!(read(&mut a)["end"], "Holds");
    run(&mut a, "graph_apply");
    ok(&mut a);
    let part = name(&mut a, "part");
    a.call("activate_document", json!({"document": part}));
    let changed = volume(&mut a);
    assert!((changed - before).abs() > 1.0, "{changed} {before}");
    a.call("save_file", json!({}));
    close_all(&mut a);

    for _ in 0..2 {
        a.call("open_file", json!({"path": "asm/Top.kproduct"}));
        let r = a.call("list_components", json!({}));
        assert_eq!(r["components"][0]["status"], "loaded", "{r}");
        let now = volume(&mut a);
        assert!((now - changed).abs() < 1e-6 * changed, "{now} {changed}");
        close_all(&mut a);
    }
}

#[test]
fn an_agent_finds_a_thickness_with_a_design_graph() {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    graph_of_bar(&mut a);
    run(&mut a, "graph_example");
    let seen = read(&mut a);
    let dimensions = seen["dimensions"].as_array().unwrap().iter();
    let is_height = |d: &&Value| d["value"] == 10.0 && d["name"].as_str().unwrap().contains("Pad");
    let mut heights = dimensions.filter(is_height);
    let height = heights.next().unwrap_or_else(|| panic!("{seen}"))["name"].clone();
    let nodes = seen["graph"]["graph"]["nodes"].as_array();
    let nodes = nodes.unwrap_or_else(|| panic!("{}", seen["graph"]));
    let is_variable = |n: &&Value| n.to_string().contains("variable");
    let variable = nodes.iter().find(is_variable).unwrap()["id"].clone();

    // A name nothing has is refused, and said so.
    let choose = |name: Value| {
        let edit = json!({"edit": "set_option", "node": variable, "name": "of",
                          "value": {"Text": name}});
        json!({"edits": [edit]})
    };
    let refused = a.try_call("graph_edit", choose(json!("No such thing")));
    assert!(refused.is_error, "{}", refused.text);
    assert!(refused.text.contains("No such thing"), "{}", refused.text);
    a.call("graph_edit", choose(height));

    run(&mut a, "graph_run");
    let seen = read(&mut a);
    assert_eq!(seen["end"], "Holds", "{}", seen["rounds"]);
    let last = seen["rounds"].as_array().unwrap().last().unwrap().clone();
    // What holds only by its tolerance is said, as in the window.
    let used = last["values"].as_array().unwrap().iter();
    let mut used = used.filter(|v| v["port"].to_string().contains("use"));
    let used = used.next().unwrap()["values"].to_string();
    let used: f64 = used
        .trim_matches(|c: char| !c.is_ascii_digit())
        .rsplit(':')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("{used}"));
    let within = last["missed_within_tolerance"].as_array().unwrap();
    assert_eq!(within.is_empty(), used <= 1.0 + 1e-9, "{last}");
    let ended = seen["ended"].as_str().unwrap();
    assert_eq!(ended.contains("tolerance"), !within.is_empty(), "{ended}");
    let found = last["design"][0][1].as_f64().unwrap();
    // Bending: 6 F l / (b t2) is the limit of 150 MPa.
    let hand = (6.0 * 100.0 * 60.0 / (20.0 * 150.0_f64)).sqrt();
    println!("found {found}, by hand {hand}");
    assert!(
        found > 0.85 * hand && found < 1.4 * hand,
        "{found} for {hand}"
    );

    // The feedback wire is taken out and put back.
    let back = seen["graph"]["feedback"][0].clone();
    let out = json!({"edits": [{"edit": "disconnect_back", "to": back["to"]}]});
    a.call("graph_edit", out);
    let feedback = read(&mut a)["graph"]["feedback"].clone();
    assert!(feedback.as_array().is_none_or(Vec::is_empty), "{feedback}");
    let again = json!({"edit": "connect_back", "from": back["from"], "to": back["to"],
                       "start": back["start"]});
    a.call("graph_edit", json!({"edits": [again]}));
    assert_eq!(read(&mut a)["graph"]["feedback"][0], back);
}
