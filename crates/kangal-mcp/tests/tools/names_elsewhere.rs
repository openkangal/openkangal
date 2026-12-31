// SPDX-License-Identifier: AGPL-3.0-or-later
//! The same names everywhere: what lies on the solids of other documents is
//! called in a product and in an analysis as a person reads it, and every
//! tool takes what another one writes (docs/design/mcp.md §4, "Names of
//! faces, edges and vertices").

use super::analysis::{bar, ok, run, set};
use super::*;

/// A product of two saved bars, their instance names and the number of
/// their pad.
fn two_bars() -> (Agent, Vec<String>, u64) {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    bar(&mut a);
    a.call("click_feature", json!({"feature": "Pad.1"}));
    let pad = a.state()["selection"][0]["id"].as_u64().unwrap();
    a.call("click_empty", json!({}));
    a.call("new_document", json!({"kind": "product"}));
    for x in [0, 60] {
        let bars = json!({"paths": ["asm/Bar.kpart"], "at": [x, 0, 0]});
        a.call("insert_components", bars);
    }
    let list = a.call("list_components", json!({}))["components"].clone();
    let rows = list.as_array().unwrap().iter();
    let names = rows
        .map(|c| c["instance"].as_str().unwrap().to_owned())
        .collect();
    (a, names, pad)
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("no text: {v}"))
}

/// The rows of the top faces of all solids.
fn tops(a: &mut Agent) -> Vec<Value> {
    let r = a.call("find_subs", json!({"kind": "face", "normal": [0, 0, 1]}));
    r["matches"].as_array().unwrap().clone()
}

/// The face selected, by its body and index.
fn selected(a: &mut Agent) -> (String, Value) {
    let item = a.state()["selection"][0].clone();
    (text(&item["body"]).to_owned(), item["index"].clone())
}

#[test]
fn a_product_is_searched_whole_and_its_faces_have_the_names_of_their_part() {
    let (mut a, bars, _) = two_bars();
    let tops = tops(&mut a);
    assert_eq!(tops.len(), 2, "one of each component: {tops:?}");
    for (row, bar) in tops.iter().zip(&bars) {
        assert_eq!(text(&row["feature"]), bar);
        assert_eq!(text(&row["made_by"]), "Pad.1");
        assert!(
            text(&row["name"]).starts_with("Face(Pad.1:EndCap."),
            "{row}"
        );
        let label = text(&row["label"]);
        assert!(label.starts_with(&format!("{bar}\\Pad.1\\")), "{row}");
        let display = text(&row["display"]);
        assert!(display.starts_with(&format!("{bar}\\Pad.1 Face.")), "{row}");
        // `list_subs` of the instance says the same.
        let listed = a.call("list_subs", json!({"feature": bar}));
        assert_eq!(text(&listed["feature"]), bar);
        let same = &listed["faces"][row["index"].as_u64().unwrap() as usize];
        for key in ["name", "label", "display"] {
            assert_eq!(same[key], row[key]);
        }
    }
    // By one component only.
    let one = json!({"feature": bars[1], "normal": [0, 0, 1]});
    let one = a.call("find_subs", one);
    assert_eq!(one["count"], 1);
    assert_eq!(text(&one["feature"]), bars[1]);
    // By the feature that made it, a face by its name, and by its index.
    let made = a.call("find_subs", json!({"kind": "face", "made_by": "Pad.1"}));
    assert_eq!(made["count"], 12, "{made}");
    let around = json!({"kind": "edge", "of_face": tops[1]["label"]});
    let around = a.call("find_subs", around);
    assert_eq!(around["count"], 4, "{around}");
    assert_eq!(text(&around["matches"][0]["feature"]), bars[1]);
    let r = a.try_call("find_subs", json!({"of_face": 0}));
    assert!(r.is_error && r.text.contains("'feature'"), "{}", r.text);
}

#[test]
fn a_face_of_a_component_is_clicked_by_any_name_a_person_reads() {
    let (mut a, bars, pad) = two_bars();
    let top = tops(&mut a).remove(1);
    let label = text(&top["label"]).to_owned();
    let short = label.split_once('\\').unwrap().1.to_owned();
    // As it was written before: by the number of the feature.
    let old = text(&top["name"]).replace("Pad.1", &format!("#{pad}"));
    // Written whole it needs no component beside it.
    for name in [&top["label"], &top["display"]] {
        a.call("click_empty", json!({}));
        a.call("click_sub", json!({"name": name}));
        assert_eq!(selected(&mut a), (bars[1].clone(), top["index"].clone()));
    }
    // With the component beside it the names of the part will do.
    for name in [text(&top["name"]), &label, &short, &old] {
        a.call("click_empty", json!({}));
        a.call("click_sub", json!({"feature": bars[1], "name": name}));
        assert_eq!(selected(&mut a), (bars[1].clone(), top["index"].clone()));
    }
    // Both bars have a face of that name: neither is taken by chance.
    let r = a.try_call("click_sub", json!({"name": short}));
    let said = r.value["failed"].as_str().unwrap_or_default();
    assert!(r.is_error, "{}", r.text);
    for bar in &bars {
        let whole = format!("{bar}\\{short}");
        assert!(said.contains(&whole), "{whole}: {said}");
    }
}

#[test]
fn an_analysis_of_a_part_and_of_a_product_names_the_faces_of_the_part() {
    let (mut a, bars, _) = two_bars();
    a.call("new_document", json!({"kind": "analysis"}));
    ok(&mut a);
    let rows = tops(&mut a);
    assert_eq!(rows.len(), 2);
    for (row, bar) in rows.iter().zip(&bars) {
        assert_eq!(text(&row["feature"]), bar);
        assert!(text(&row["label"]).starts_with(&format!("{bar}\\Pad.1\\")));
    }

    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    bar(&mut a);
    a.call("new_document", json!({"kind": "analysis"}));
    ok(&mut a);
    let top = tops(&mut a).remove(0);
    let label = text(&top["label"]);
    assert!(label.starts_with("Pad.1\\EndCap."), "{top}");
    assert!(text(&top["name"]).starts_with("Face(Pad.1:"), "{top}");
    assert!(text(&top["display"]).starts_with("Pad.1 Face."), "{top}");
    let around = a.call("find_subs", json!({"kind": "edge", "of_face": label}));
    assert_eq!(around["count"], 4, "{around}");
}

#[test]
fn the_rows_of_search_are_the_names_found() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    run(&mut a, "search");
    set(&mut a, "f_search_text", json!("name=Pad*"));
    let found = dialog_field(&a.state(), "f_search_found");
    assert_eq!(found["rows"], json!(["Pad.1"]), "{found}");
}

#[test]
fn a_dialog_without_a_title_of_its_own_has_the_name_of_its_command() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    run(&mut a, "make_check");
    let dialog = a.state()["dialog"].clone();
    assert_eq!(dialog["command"], "make_check", "{dialog}");
    let commands = a.call("list_commands", json!({"full": true}));
    let mut rows = commands["commands"].as_array().unwrap().iter();
    let row = rows.find(|c| c["id"] == "make_check").unwrap();
    assert_eq!(dialog["title"], row["name"]);
}
