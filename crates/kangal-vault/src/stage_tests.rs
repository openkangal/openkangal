// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of search, baselines, change requests and Verify.

use super::tests::{alice, ctx, part, product, vault};
use super::*;

/// A gear box: the Case (nomenclature "housing") and the Shaft in Box.
fn gear_box() -> (Vault<MemoryStore>, MemoryStore) {
    let (mut v, store) = vault();
    let case = part("p1", "Case", "CAS-1", 8.0).replace(
        r#""part_number":"CAS-1""#,
        r#""part_number":"CAS-1","nomenclature":"Gear housing","custom":{"Supplier":"Foundry"}"#,
    );
    v.save_new(&alice(), &case, "").unwrap();
    let bob = ctx("bob", None, 22);
    v.save_new(&bob, &part("p2", "Shaft", "SHF-1", 40.0), "")
        .unwrap();
    let text = product(
        "a1",
        "Box",
        &[("p1", "Case"), ("p2", "Shaft"), ("x", "Bolt")],
    );
    v.save_new(&ctx("alice", None, 23), &text, "").unwrap();
    (v, store)
}

fn change(v: &mut Vault<MemoryStore>, id: &str, name: &str, depth: f64) {
    v.check_out(&alice(), id, "/w").unwrap();
    v.check_in(&alice(), id, &part(id, name, "N-2", depth), "", false)
        .unwrap();
}

#[test]
fn search_takes_words_of_the_properties_the_state_the_author_and_the_days() {
    let (mut v, _) = gear_box();
    let mut found = |q: Query| -> Vec<String> {
        let items = v.search(&q).unwrap();
        items.into_iter().map(|i| i.name).collect()
    };
    assert_eq!(found(Query::words("housing gear")), ["Case"]);
    assert_eq!(found(Query::words("foundry cas-1")), ["Case"]);
    assert!(found(Query::words("housing shaft")).is_empty());
    let by = |author: &str, from: &str, to: &str| Query {
        author: author.into(),
        from: from.into(),
        to: to.into(),
        ..Default::default()
    };
    assert_eq!(found(by("Bob", "", "")), ["Shaft"]);
    assert_eq!(found(by("", "2026-12-22", "")), ["Box", "Shaft"]);
    // The last day counts whole, and so does a month.
    assert_eq!(found(by("", "", "2026-12-22")), ["Case", "Shaft"]);
    assert_eq!(found(by("", "2026-12", "2026-12")).len(), 3);
    assert!(found(by("", "2027", "")).is_empty());
    let released = Query {
        state: Some(State::Released),
        ..Default::default()
    };
    assert!(found(released).is_empty());
}

#[test]
fn a_baseline_keeps_the_iterations_whatever_comes_later() {
    let (mut v, _) = gear_box();
    let b = v
        .make_baseline(&alice(), "March delivery", "a1", None, "shipped")
        .unwrap();
    assert_eq!(b.top().unwrap().name, "Box");
    assert_eq!(b.missing, ["Bolt"]);
    change(&mut v, "p2", "Shaft", 44.0);
    let b = v.baseline(" march DELIVERY ").unwrap().unwrap();
    assert_eq!(b.label_of("p2"), Some("A.1"));
    assert_eq!(b.entries.len(), 3);
    assert_eq!(v.resolve("p2", Rule::Latest, None).unwrap().unwrap(), "A.2");
    // The name is taken; another one holds the state of now.
    let again = v.make_baseline(&alice(), "March Delivery", "a1", None, "");
    assert_eq!(again, Err(Error::NameTaken("March Delivery".into())));
    v.make_baseline(&ctx("bob", None, 30), "Part", "p2", None, "")
        .unwrap();
    let names: Vec<String> = v.baselines().unwrap().into_iter().map(|b| b.name).collect();
    assert_eq!(names, ["Part", "March delivery"]);
    assert_eq!(v.baseline("none").unwrap(), None);
}

#[test]
fn a_change_is_decided_by_a_person_and_releases_all_its_items_at_once() {
    let (mut v, _) = gear_box();
    for id in ["p1", "p2"] {
        v.promote(&alice(), id, None, false).unwrap();
        v.promote(&alice(), id, None, false).unwrap();
    }
    let ids = ["p1".to_owned(), "p2".to_owned()];
    let c = v
        .request_change(&alice(), "C-1", "the shaft bends", &ids)
        .unwrap();
    assert_eq!(c.items[1].from, "A");
    let agent = ctx("alice", Some("helper"), 24);
    let mut step = |ctx: &Ctx, reject| v.move_change(ctx, "C-1", reject, "").map(|c| c.state());
    assert_eq!(step(&agent, false), Ok(ChangeState::Submitted));
    assert!(step(&agent, false).is_err(), "only a person approves");
    assert_eq!(step(&alice(), false), Ok(ChangeState::Approved));
    // No new revisions yet: refused, and nothing is released.
    let refused = step(&alice(), false).unwrap_err().to_string();
    assert!(refused.contains("Case, Shaft"), "{refused}");
    for (id, name) in [("p1", "Case"), ("p2", "Shaft")] {
        v.revise(&alice(), id, "/w").unwrap();
        v.check_in(&alice(), id, &part(id, name, "N-2", 50.0), "", false)
            .unwrap();
    }
    let c = v.move_change(&alice(), "C-1", false, "done").unwrap();
    assert_eq!(c.state(), ChangeState::Implemented);
    for id in ["p1", "p2"] {
        let s = v.status(id).unwrap().unwrap();
        // Revise made B.1, the changed content checked in after it B.2.
        assert_eq!((s.label.as_str(), s.state), ("B.2", State::Released));
    }
    v.move_change(&alice(), "C-1", false, "").unwrap();
    let last = v.move_change(&alice(), "C-1", false, "");
    assert!(matches!(
        last,
        Err(Error::BadChange(ChangeState::Closed, _))
    ));
    // Another one is turned down, and stays so.
    v.request_change(&alice(), "C-2", "", &ids).unwrap();
    assert!(v.move_change(&alice(), "C-2", true, "").is_err());
    v.move_change(&alice(), "C-2", false, "").unwrap();
    let c = v
        .move_change(&alice(), "C-2", true, "not worth it")
        .unwrap();
    assert_eq!(c.state(), ChangeState::Rejected);
    assert!(v.move_change(&alice(), "C-2", false, "").is_err());
    assert_eq!(v.changes().unwrap().len(), 2);
}

#[test]
fn verify_names_what_is_missing_damaged_or_loose() {
    let (mut v, mut store) = gear_box();
    assert_eq!(v.verify().unwrap(), (3, Vec::new()));
    let key = |v: &mut Vault<MemoryStore>, id: &str| {
        let item = v.item(id).unwrap().unwrap();
        crate::vault::object_key(&item.revisions[0].iterations[0].hash).unwrap()
    };
    let (case, shaft) = (key(&mut v, "p1"), key(&mut v, "p2"));
    store.delete(&case).unwrap();
    store.put(&shaft, r#"{"document": {"name": "x"}}"#).unwrap();
    store.put("items/bad.json", "{").unwrap();
    store.put("locks/gone.lock", "{}").unwrap();
    let (_, faults) = v.verify().unwrap();
    assert_eq!(
        faults,
        [
            Fault::Item("items/bad.json".into()),
            Fault::Missing("Case".into(), "A.1".into()),
            Fault::Damaged("Shaft".into(), "A.1".into()),
            Fault::LooseLock("gone".into()),
        ]
    );
}
