// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use serde_json::{json, Value};

pub(super) fn ctx(user: &str, agent: Option<&str>, day: u32) -> Ctx {
    Ctx {
        actor: Actor {
            name: user.into(),
            email: None,
            agent: agent.map(str::to_owned),
        },
        now: format!("2026-12-{day:02}T09:00:00Z"),
    }
}

pub(super) fn alice() -> Ctx {
    ctx("alice", None, 20)
}

/// A part file: `features` is what the tests change.
pub(super) fn part(id: &str, name: &str, pn: &str, depth: f64) -> String {
    json!({"format": "kpart", "version": 1, "id": id, "modified": "x",
        "document": {"name": name, "next_id": 3, "properties": {"part_number": pn},
            "features": [
                {"id": 1, "name": "Sketch.1", "kind": {"Sketch": {"w": 30.0}}},
                {"id": 2, "name": "Pad.1", "kind": {"Pad": {"depth": depth}}}]}})
    .to_string()
}

pub(super) fn product(id: &str, name: &str, links: &[(&str, &str)]) -> String {
    let docs: Vec<Value> = links
        .iter()
        .map(|(i, n)| json!({"id": i, "kind": "part", "name": n, "path": format!("{n}.kpart")}))
        .collect();
    json!({"format": "kproduct", "version": 1, "id": id,
        "document": {"name": name, "next_id": 2, "part_number": "ASM-1",
            "documents": docs, "components": []}})
    .to_string()
}

pub(super) fn vault() -> (Vault<MemoryStore>, MemoryStore) {
    let store = MemoryStore::new();
    let v = Vault::create(store.clone(), "Test", "2026-12-20T08:00:00Z").unwrap();
    (v, store)
}

#[test]
fn a_vault_is_made_once_and_opens_again() {
    let (_, store) = vault();
    assert!(matches!(
        Vault::create(store.clone(), "Again", "2026-12-20T08:00:00Z"),
        Err(Error::VaultExists)
    ));
    let v = Vault::open(store).unwrap();
    assert_eq!(v.settings().name, "Test");
    assert!(!v.settings().agents_may_release);
    assert!(matches!(
        Vault::open(MemoryStore::new()),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn save_to_vault_makes_an_item_at_a_1_in_work_with_the_revision_in_the_envelope() {
    let (mut v, _) = vault();
    let s = v
        .save_new(&alice(), &part("p1", "Bracket", "BRK-001", 8.0), "first")
        .unwrap();
    assert_eq!(s.label, "A.1");
    let st = v.status("p1").unwrap().unwrap();
    assert_eq!((st.state, st.lock.is_none()), (State::InWork, true));
    assert_eq!(st.item.part_number.as_deref(), Some("BRK-001"));
    let file: Value = serde_json::from_str(&s.text).unwrap();
    assert_eq!(file["revision"]["label"], "A.1");
    assert_eq!(file["revision"]["author"], "alice");
    assert_eq!(file["revision"]["comment"], "first");
    // The stored hash is the content hash of the document member.
    assert_eq!(
        file["revision"]["content_hash"],
        content_hash::file_content_hash(&file).unwrap()
    );
    assert!(matches!(
        v.save_new(&alice(), &part("p1", "Bracket", "BRK-001", 8.0), ""),
        Err(Error::AlreadyInVault(_))
    ));
    assert!(matches!(
        v.save_new(&alice(), "{}", ""),
        Err(Error::Invalid(_))
    ));
    // An id that would name a file outside the vault is refused.
    for bad in ["../x", "a/b", "a\\b", ".hidden", "C:x", ""] {
        assert!(
            matches!(
                v.save_new(&alice(), &part(bad, "X", "X", 1.0), ""),
                Err(Error::Invalid(_))
            ),
            "{bad}"
        );
    }
}

#[test]
fn check_out_locks_check_in_makes_an_iteration_and_unchanged_makes_none() {
    let (mut v, store) = vault();
    v.save_new(&alice(), &part("p1", "Bracket", "BRK-001", 8.0), "")
        .unwrap();
    let out = v.check_out(&alice(), "p1", "/work/Bracket.kpart").unwrap();
    assert_eq!(out.label, "A.1");
    // Someone else sees the lock; so does the owner asking twice.
    let bob = ctx("bob", None, 21);
    assert!(matches!(
        v.check_out(&bob, "p1", "/w/b.kpart"),
        Err(Error::CheckedOutBy(u, _)) if u == "alice"
    ));
    assert!(matches!(
        v.check_out(&alice(), "p1", "/w/a.kpart"),
        Err(Error::CheckedOutBy(..))
    ));
    assert_eq!(
        v.lock("p1").unwrap().unwrap().work_path,
        "/work/Bracket.kpart"
    );
    // Bob cannot check in or undo someone else's work.
    assert!(matches!(
        v.check_in(&bob, "p1", &out.text, "x", false),
        Err(Error::NotCheckedOutByYou(_))
    ));
    assert!(matches!(
        v.undo_check_out(&bob, "p1"),
        Err(Error::NotCheckedOutByYou(_))
    ));
    // Unchanged: no iteration, the lock goes.
    let same = v
        .check_in(&alice(), "p1", &out.text, "nothing", false)
        .unwrap();
    assert!(!same.changed);
    assert_eq!(same.label, "A.1");
    assert!(v.lock("p1").unwrap().is_none());
    // Changed: A.2.
    v.check_out(&alice(), "p1", "/work/Bracket.kpart").unwrap();
    let deeper = part("p1", "Bracket", "BRK-001", 12.0);
    let c = v
        .check_in(&alice(), "p1", &deeper, "deeper pad", false)
        .unwrap();
    assert_eq!((c.changed, c.label.as_str()), (true, "A.2"));
    assert!(v.lock("p1").unwrap().is_none());
    // Not checked out any more.
    assert!(matches!(
        v.check_in(&alice(), "p1", &deeper, "", false),
        Err(Error::NotCheckedOut)
    ));
    // Both iterations can be read back.
    let a1: Value = serde_json::from_str(&v.read("p1", "A.1").unwrap()).unwrap();
    let a2: Value = serde_json::from_str(&v.read("p1", "A.2").unwrap()).unwrap();
    assert_eq!(a1["document"]["features"][1]["kind"]["Pad"]["depth"], 8.0);
    assert_eq!(a2["document"]["features"][1]["kind"]["Pad"]["depth"], 12.0);
    assert_eq!(a2["revision"]["comment"], "deeper pad");
    // Undo Check Out takes the lock back.
    v.check_out(&alice(), "p1", "/w").unwrap();
    v.undo_check_out(&alice(), "p1").unwrap();
    assert!(v.lock("p1").unwrap().is_none());
    // The wrong document is refused.
    v.check_out(&alice(), "p1", "/w").unwrap();
    assert!(matches!(
        v.check_in(&alice(), "p1", &part("other", "X", "X", 1.0), "", false),
        Err(Error::WrongDocument)
    ));
    // Objects are written once: A.1, A.2 (the unchanged check-in added none).
    let objects = store
        .keys()
        .iter()
        .filter(|k| k.starts_with("objects/"))
        .count();
    assert_eq!(objects, 2);
}

#[test]
fn a_changed_envelope_alone_is_no_new_iteration() {
    let (mut v, _) = vault();
    let text = part("p1", "Bracket", "BRK-001", 8.0);
    v.save_new(&alice(), &text, "").unwrap();
    v.check_out(&alice(), "p1", "/w").unwrap();
    let mut file: Value = serde_json::from_str(&text).unwrap();
    file["modified"] = "2030-01-01T00:00:00Z".into();
    file["written_by"] = json!({"application": "Other", "version": "9"});
    let c = v
        .check_in(&alice(), "p1", &file.to_string(), "", false)
        .unwrap();
    assert!(!c.changed);
}

#[test]
fn links_are_pinned_without_path_hints_and_keep_their_pin() {
    let (mut v, _) = vault();
    v.save_new(&alice(), &part("p1", "Bracket", "BRK-001", 8.0), "")
        .unwrap();
    // A second iteration of the part.
    v.check_out(&alice(), "p1", "/w").unwrap();
    v.check_in(
        &alice(),
        "p1",
        &part("p1", "Bracket", "BRK-001", 9.0),
        "",
        false,
    )
    .unwrap();
    // The product links the part (and a part that is not in the vault).
    let text = product("a1", "Asm", &[("p1", "Bracket"), ("ghost", "Ghost")]);
    let s = v.save_new(&alice(), &text, "").unwrap();
    assert_eq!(s.unvaulted, ["Ghost"]);
    let file: Value = serde_json::from_str(&s.text).unwrap();
    let links = &file["document"]["documents"];
    assert_eq!(links[0]["revision"]["label"], "A.2");
    assert!(links[0].get("path").is_none());
    assert!(links[1].get("revision").is_none());
    // The part moves on; the product's pin stays until it is replaced.
    v.check_out(&alice(), "p1", "/w").unwrap();
    v.check_in(
        &alice(),
        "p1",
        &part("p1", "Bracket", "BRK-001", 10.0),
        "",
        false,
    )
    .unwrap();
    v.check_out(&alice(), "a1", "/w").unwrap();
    let c = v.check_in(&alice(), "a1", &s.text, "", false).unwrap();
    assert!(!c.changed, "a pin the item still has is kept");
    let item = v.item("a1").unwrap().unwrap();
    assert_eq!(
        item.revisions[0].iterations[0].links[0].label.as_deref(),
        Some("A.2")
    );
    assert_eq!(v.newer_than("p1", "A.2").unwrap().as_deref(), Some("A.3"));
    let stale = v.newer_links("a1", "A.1").unwrap();
    assert_eq!(
        (stale[0].0.name.as_str(), stale[0].1.as_str()),
        ("Bracket", "A.3")
    );
    // Replace by latest: a check-in that repins moves the pin on.
    v.check_out(&alice(), "a1", "/w").unwrap();
    let c = v.check_in(&alice(), "a1", &s.text, "repin", true).unwrap();
    assert_eq!((c.changed, c.label.as_str()), (true, "A.2"));
    assert!(v.newer_links("a1", "A.2").unwrap().is_empty());
    assert_eq!(v.newer_than("p1", "A.3").unwrap(), None);
}

#[test]
fn the_lifecycle_moves_one_step_and_freezing_refuses_check_out() {
    let (mut v, _) = vault();
    v.save_new(&alice(), &part("p1", "Bracket", "BRK-001", 8.0), "")
        .unwrap();
    v.check_out(&alice(), "p1", "/w").unwrap();
    assert!(matches!(
        v.promote(&alice(), "p1", None, false),
        Err(Error::StillCheckedOut(_))
    ));
    v.undo_check_out(&alice(), "p1").unwrap();
    let m = v.promote(&alice(), "p1", None, false).unwrap();
    assert_eq!((m.from, m.to), (State::InWork, State::Frozen));
    assert!(matches!(
        v.check_out(&alice(), "p1", "/w"),
        Err(Error::NotInWork(State::Frozen))
    ));
    // Frozen goes back; released does not.
    v.demote(&alice(), "p1", None).unwrap();
    assert_eq!(v.status("p1").unwrap().unwrap().state, State::InWork);
    v.promote(&alice(), "p1", None, false).unwrap();
    v.promote(&alice(), "p1", None, false).unwrap();
    assert_eq!(v.status("p1").unwrap().unwrap().state, State::Released);
    assert!(matches!(
        v.demote(&alice(), "p1", None),
        Err(Error::BadMove(State::Released, _))
    ));
    // Revise a Released revision: B.1, In Work, checked out.
    let r = v.revise(&alice(), "p1", "/w/b").unwrap();
    assert_eq!(r.label, "B.1");
    let st = v.status("p1").unwrap().unwrap();
    assert_eq!((st.state, st.label.as_str()), (State::InWork, "B.1"));
    assert_eq!(st.lock.unwrap().label, "B.1");
    assert_eq!(
        st.item.revisions[0].state,
        State::Released,
        "A stays released"
    );
    // Revise needs a Released revision.
    assert!(matches!(
        v.revise(&alice(), "p1", "/w"),
        Err(Error::BadMove(State::InWork, _))
    ));
    // B.2 then Obsolete for A is a person's job; letters skip I O Q S X Z.
    let c = v
        .check_in(
            &alice(),
            "p1",
            &part("p1", "Bracket", "BRK-001", 11.0),
            "",
            false,
        )
        .unwrap();
    assert_eq!(c.label, "B.2");
    for _ in 0..2 {
        v.promote(&alice(), "p1", None, false).unwrap();
    }
    let r = v.revise(&alice(), "p1", "/w").unwrap();
    assert_eq!(r.label, "C.1");
    v.undo_check_out(&alice(), "p1").unwrap();
    v.promote(&alice(), "p1", Some("A"), false).unwrap();
    assert_eq!(
        v.item("p1").unwrap().unwrap().revision("A").unwrap().state,
        State::Obsolete
    );
    assert!(matches!(
        v.promote(&alice(), "p1", Some("A"), false),
        Err(Error::BadMove(State::Obsolete, _))
    ));
}

#[test]
fn a_release_needs_released_links_and_can_promote_them_too() {
    let (mut v, _) = vault();
    v.save_new(&alice(), &part("p1", "Bracket", "BRK-001", 8.0), "")
        .unwrap();
    v.save_new(&alice(), &part("p2", "Shaft", "SHF-001", 3.0), "")
        .unwrap();
    v.save_new(
        &alice(),
        &product("a1", "Asm", &[("p1", "Bracket"), ("p2", "Shaft")]),
        "",
    )
    .unwrap();
    v.promote(&alice(), "a1", None, false).unwrap();
    match v.promote(&alice(), "a1", None, false) {
        Err(Error::ReleaseBlocked(b)) => {
            assert_eq!(b.len(), 2);
            assert_eq!(b[0].state, Some(State::InWork));
            assert_eq!(b[0].label.as_deref(), Some("A.1"));
        }
        other => panic!("{other:?}"),
    }
    // Promote them too: the parts go In Work -> Frozen -> Released first.
    let m = v.promote(&alice(), "a1", None, true).unwrap();
    assert_eq!(m.to, State::Released);
    assert!(m
        .also
        .iter()
        .any(|(n, _, s)| n == "Bracket" && *s == State::Released));
    for id in ["p1", "p2", "a1"] {
        assert_eq!(v.status(id).unwrap().unwrap().state, State::Released);
    }
    // A link to a document that is not in the vault cannot be promoted.
    v.save_new(&alice(), &product("a2", "Loose", &[("ghost", "Ghost")]), "")
        .unwrap();
    v.promote(&alice(), "a2", None, false).unwrap();
    assert!(matches!(
        v.promote(&alice(), "a2", None, true),
        Err(Error::ReleaseBlocked(b)) if b[0].state.is_none()
    ));
}

#[test]
fn agents_may_freeze_but_not_release_unless_a_person_allows_it() {
    let (mut v, _) = vault();
    let agent = ctx("alice", Some("agent-client"), 21);
    v.save_new(&agent, &part("p1", "Bracket", "BRK-001", 8.0), "by agent")
        .unwrap();
    v.check_out(&agent, "p1", "/w").unwrap();
    v.check_in(
        &agent,
        "p1",
        &part("p1", "Bracket", "BRK-001", 9.0),
        "",
        false,
    )
    .unwrap();
    v.promote(&agent, "p1", None, false).unwrap();
    assert!(matches!(
        v.promote(&agent, "p1", None, false),
        Err(Error::HumanOnly(State::Released))
    ));
    assert!(matches!(
        v.set_agents_may_release(&agent, true),
        Err(Error::HumanOnly(_))
    ));
    v.set_agents_may_release(&alice(), true).unwrap();
    assert!(v.settings().agents_may_release);
    v.promote(&agent, "p1", None, false).unwrap();
    // The setting is kept, and every event says who made it.
    let again = Vault::open(v.store_for_tests()).unwrap();
    assert!(again.settings().agents_may_release);
    let events = v.events(Some("p1")).unwrap();
    assert!(events
        .iter()
        .all(|e| e.agent.as_deref() == Some("agent-client")));
    assert!(events.iter().any(|e| e.action == "promote"));
}

#[test]
fn where_used_and_impact_follow_the_pins_to_the_top() {
    let (mut v, _) = vault();
    v.save_new(&alice(), &part("p1", "Bolt", "BLT-1", 2.0), "")
        .unwrap();
    v.save_new(&alice(), &product("sub", "Sub", &[("p1", "Bolt")]), "")
        .unwrap();
    let top = json!({"format": "kproduct", "version": 1, "id": "top",
        "document": {"name": "Top", "next_id": 1, "documents":
            [{"id": "sub", "kind": "product", "name": "Sub"}], "components": []}});
    v.save_new(&alice(), &top.to_string(), "").unwrap();
    let used = v.where_used("p1", None).unwrap();
    assert_eq!(used.len(), 1);
    assert_eq!(
        (used[0].name.as_str(), used[0].pinned.as_str()),
        ("Sub", "A.1")
    );
    // A revision that is not the one pinned is not used.
    assert!(v.where_used("p1", Some("B")).unwrap().is_empty());
    let impact = v.impact("p1", None).unwrap();
    let names: Vec<(&str, usize)> = impact
        .iter()
        .map(|r| (r.usage.name.as_str(), r.depth))
        .collect();
    assert_eq!(names, [("Sub", 1), ("Top", 2)]);
    assert!(v.where_used("top", None).unwrap().is_empty());
}

#[test]
fn open_rules_pick_the_iteration() {
    let (mut v, _) = vault();
    v.save_new(&alice(), &part("p1", "Bracket", "BRK-001", 8.0), "")
        .unwrap();
    v.promote(&alice(), "p1", None, false).unwrap();
    v.promote(&alice(), "p1", None, false).unwrap();
    v.revise(&alice(), "p1", "/w").unwrap();
    v.check_in(
        &alice(),
        "p1",
        &part("p1", "Bracket", "BRK-001", 9.0),
        "",
        false,
    )
    .unwrap();
    let r =
        |v: &mut Vault<MemoryStore>, rule, pin: Option<&str>| v.resolve("p1", rule, pin).unwrap();
    assert_eq!(r(&mut v, Rule::Latest, None).as_deref(), Some("B.2"));
    assert_eq!(
        r(&mut v, Rule::LatestReleased, None).as_deref(),
        Some("A.1")
    );
    assert_eq!(
        r(&mut v, Rule::AsSaved, Some("A.1")).as_deref(),
        Some("A.1")
    );
    // A pin the item does not have falls back to the newest.
    assert_eq!(
        r(&mut v, Rule::AsSaved, Some("Z.9")).as_deref(),
        Some("B.2")
    );
    assert_eq!(v.resolve("nope", Rule::Latest, None).unwrap(), None);
}

#[test]
fn promote_iteration_copies_an_old_state_as_the_newest_and_history_stays() {
    let (mut v, _) = vault();
    v.save_new(&alice(), &part("p1", "Bracket", "BRK-001", 8.0), "start")
        .unwrap();
    v.check_out(&alice(), "p1", "/w").unwrap();
    v.check_in(
        &alice(),
        "p1",
        &part("p1", "Bracket", "BRK-001", 20.0),
        "too deep",
        false,
    )
    .unwrap();
    assert!(matches!(
        v.promote_iteration(&alice(), "p1", "A.9"),
        Err(Error::NoSuchRevision(_))
    ));
    let new = v.promote_iteration(&alice(), "p1", "A.1").unwrap();
    assert_eq!(new, "A.3");
    let item = v.item("p1").unwrap().unwrap();
    let its = &item.revisions[0].iterations;
    assert_eq!(its.len(), 3);
    assert_eq!(its[2].hash, its[0].hash);
    assert_eq!(its[1].comment, "too deep", "history is not rewritten");
    assert_eq!(its[2].comment, "Promoted from A.1");
    // Not while it is checked out, not once it is frozen.
    v.check_out(&alice(), "p1", "/w").unwrap();
    assert!(matches!(
        v.promote_iteration(&alice(), "p1", "A.1"),
        Err(Error::StillCheckedOut(_))
    ));
    v.undo_check_out(&alice(), "p1").unwrap();
    v.promote(&alice(), "p1", None, false).unwrap();
    assert!(matches!(
        v.promote_iteration(&alice(), "p1", "A.1"),
        Err(Error::NotInWork(State::Frozen))
    ));
}

#[test]
fn search_finds_by_name_part_number_and_state() {
    let (mut v, _) = vault();
    v.save_new(&alice(), &part("p1", "Bracket", "BRK-001", 8.0), "")
        .unwrap();
    v.save_new(&alice(), &part("p2", "Shaft", "SHF-001", 8.0), "")
        .unwrap();
    v.promote(&alice(), "p2", None, false).unwrap();
    let names = |items: Vec<Item>| items.into_iter().map(|i| i.name).collect::<Vec<_>>();
    assert_eq!(names(v.search(&Query::words("brk")).unwrap()), ["Bracket"]);
    assert_eq!(
        names(
            v.search(&Query {
                state: Some(State::Frozen),
                ..Default::default()
            })
            .unwrap()
        ),
        ["Shaft"]
    );
    assert_eq!(
        names(v.search(&Query::words("")).unwrap()),
        ["Bracket", "Shaft"]
    );
    assert!(v.search(&Query::words("zzz")).unwrap().is_empty());
}

#[test]
fn compare_lists_added_removed_renamed_changed_and_reordered_features() {
    let a = part("p1", "Bracket", "BRK-001", 8.0);
    let mut b: Value = serde_json::from_str(&part("p1", "Bracket", "BRK-001", 12.0)).unwrap();
    b["document"]["features"][0]["name"] = "Base sketch".into();
    b["document"]["features"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": 3, "name": "Hole.1", "kind": {"Hole": {"d": 5.0}}}));
    let diff = compare(&a, &b.to_string()).unwrap();
    let find = |k: ChangeKind, id: &str| diff.iter().find(|c| c.kind == k && c.id == id);
    assert_eq!(find(ChangeKind::Added, "3").unwrap().name, "Hole.1");
    assert_eq!(
        find(ChangeKind::Renamed, "1").unwrap().detail,
        "Sketch.1 -> Base sketch"
    );
    let changed = find(ChangeKind::Changed, "2").unwrap();
    assert!(
        changed.detail.contains("kind.Pad.depth: 8.0 -> 12.0"),
        "{}",
        changed.detail
    );
    // Reverse: the hole is removed.
    let back = compare(&b.to_string(), &a).unwrap();
    assert!(back
        .iter()
        .any(|c| c.kind == ChangeKind::Removed && c.id == "3"));
    // Same features in another order.
    let mut c: Value = serde_json::from_str(&a).unwrap();
    c["document"]["features"].as_array_mut().unwrap().reverse();
    let moved = compare(&a, &c.to_string()).unwrap();
    assert!(moved.iter().any(|c| c.kind == ChangeKind::Reordered));
    assert!(compare(&a, &a).unwrap().is_empty());
}

#[test]
fn compare_of_products_shows_components_moved_and_links_repinned() {
    let mk = |label: &str, x: f64| {
        json!({"format": "kproduct", "id": "a1", "document": {"name": "Asm",
            "documents": [{"id": "p1", "name": "Bolt", "revision": {"label": label}}],
            "components": [{"id": 1, "instance": "Bolt.1",
                "placement": {"translation": [x, 0.0, 0.0]}}]}})
        .to_string()
    };
    let d = compare(&mk("A.1", 0.0), &mk("A.2", 30.0)).unwrap();
    let moved = d.iter().find(|c| c.kind == ChangeKind::Moved).unwrap();
    assert_eq!((moved.scope, moved.id.as_str()), ("component", "1"));
    let re = d.iter().find(|c| c.kind == ChangeKind::Repinned).unwrap();
    assert_eq!(re.detail, "A.1 -> A.2");
}

#[test]
fn two_users_on_one_folder_see_each_others_locks() {
    let (mut v, store) = vault();
    v.save_new(&alice(), &part("p1", "Bracket", "BRK-001", 8.0), "")
        .unwrap();
    let mut other = Vault::open(store).unwrap();
    v.check_out(&alice(), "p1", "/work/a").unwrap();
    let bob = ctx("bob", None, 21);
    assert!(matches!(
        other.check_out(&bob, "p1", "/work/b"),
        Err(Error::CheckedOutBy(u, _)) if u == "alice"
    ));
    assert_eq!(
        other.status("p1").unwrap().unwrap().lock.unwrap().user,
        "alice"
    );
    v.undo_check_out(&alice(), "p1").unwrap();
    other.check_out(&bob, "p1", "/work/b").unwrap();
}

/// A newer program changed the layout while the vault was open here.
#[test]
fn a_vault_a_newer_program_took_over_is_not_written() {
    let (mut v, mut store) = vault();
    v.save_new(&alice(), &part("p1", "Bracket", "BRK-001", 8.0), "")
        .unwrap();
    let mut settings: Value =
        serde_json::from_str(&store.get("vault.json").unwrap().unwrap()).unwrap();
    settings["version"] = json!(99);
    store.put("vault.json", &settings.to_string()).unwrap();
    let item = store.get("items/p1.json").unwrap();
    let refused = v.set_agents_may_release(&alice(), true).unwrap_err();
    assert!(refused.to_string().contains("newer"), "{refused}");
    assert!(!v.settings().agents_may_release);
    assert!(v.promote(&alice(), "p1", None, false).is_err());
    let left = store.get("vault.json").unwrap().unwrap();
    assert_eq!(left, settings.to_string());
    assert_eq!(store.get("items/p1.json").unwrap(), item);
}

/// Item files other programs or a broken disk left: no panic, no key made of
/// their text, a reason that names the item.
#[test]
fn damaged_item_files_are_refused_not_followed() {
    let (mut v, mut store) = vault();
    v.save_new(&alice(), &part("p1", "Bracket", "BRK-001", 8.0), "")
        .unwrap();
    let good = store.get("items/p1.json").unwrap().unwrap();
    let changed = |change: &dyn Fn(&mut Value)| {
        let mut item: Value = serde_json::from_str(&good).unwrap();
        change(&mut item);
        item.to_string()
    };
    // Bytes 1 and 2 are one letter: cutting after two bytes once panicked.
    for hash in ["sha256:a\u{e9}bc", "", "ab", "../../../etc/passwd"] {
        let text = changed(&|i| i["revisions"][0]["iterations"][0]["hash"] = json!(hash));
        store.put("items/p1.json", &text).unwrap();
        assert!(
            matches!(v.read("p1", "A.1"), Err(Error::Invalid(_))),
            "{hash:?}"
        );
    }
    // The newest number there is has no next one.
    let text = changed(&|i| i["revisions"][0]["iterations"][0]["number"] = json!(u32::MAX));
    store.put("items/p1.json", &text).unwrap();
    let last = format!("A.{}", u32::MAX);
    assert!(matches!(
        v.promote_iteration(&alice(), "p1", &last),
        Err(Error::Invalid(_))
    ));
    // No revision at all, met by a Check In.
    store.put("items/p1.json", &good).unwrap();
    v.check_out(&alice(), "p1", "/w").unwrap();
    store
        .put("items/p1.json", &changed(&|i| i["revisions"] = json!([])))
        .unwrap();
    let mine = part("p1", "Bracket", "BRK-001", 9.0);
    assert!(matches!(
        v.check_in(&alice(), "p1", &mine, "", false),
        Err(Error::Invalid(_))
    ));
    // The file of another item: written back it would replace that one.
    store
        .put("items/p1.json", &changed(&|i| i["id"] = json!("p2")))
        .unwrap();
    assert!(matches!(v.item("p1"), Err(Error::Invalid(_))));
    assert!(v.items().unwrap().is_empty());
}

#[test]
fn a_link_with_a_path_for_an_id_names_no_item() {
    let (mut v, mut store) = vault();
    // What such a key would reach in a store that joins it to a path.
    store.put("items/../secret.json", "{}").unwrap();
    let text = product("a1", "Asm", &[("../secret", "Secret")]);
    let saved = v.save_new(&alice(), &text, "").unwrap();
    assert_eq!(saved.unvaulted, ["Secret"]);
    assert_eq!(v.item("../secret").unwrap(), None);
    assert_eq!(v.lock("../secret").unwrap(), None);
}

#[test]
fn events_are_logged_under_a_month_whatever_the_clock_says() {
    let (mut v, store) = vault();
    let mut odd = alice();
    odd.now = "../../ab".into();
    v.save_new(&odd, &part("p1", "Bracket", "BRK-001", 8.0), "")
        .unwrap();
    v.check_out(&alice(), "p1", "/w").unwrap();
    let logs: Vec<String> = store
        .keys()
        .into_iter()
        .filter(|k| k.starts_with("log/"))
        .collect();
    assert_eq!(logs, ["log/0000-00.jsonl", "log/2026-12.jsonl"]);
}

/// A shared folder in which someone else changes the item at the moment its
/// lock is looked at.
struct Meddled {
    inner: MemoryStore,
    /// The item as the other one writes it, once.
    meanwhile: Option<String>,
}

impl VaultStore for Meddled {
    fn get(&mut self, key: &str) -> Result<Option<String>, String> {
        if key.starts_with("locks/") {
            if let Some(text) = self.meanwhile.take() {
                self.inner.put("items/p1.json", &text)?;
            }
        }
        self.inner.get(key)
    }
    fn put(&mut self, key: &str, text: &str) -> Result<(), String> {
        self.inner.put(key, text)
    }
    fn put_new(&mut self, key: &str, text: &str) -> Result<bool, String> {
        self.inner.put_new(key, text)
    }
    fn delete(&mut self, key: &str) -> Result<(), String> {
        self.inner.delete(key)
    }
    fn list(&mut self, prefix: &str) -> Result<Vec<String>, String> {
        self.inner.list(prefix)
    }
    fn append(&mut self, key: &str, line: &str) -> Result<(), String> {
        self.inner.append(key, line)
    }
}

#[test]
fn what_someone_else_wrote_meanwhile_is_not_overwritten() {
    let (mut v, mut store) = vault();
    v.save_new(&alice(), &part("p1", "Bracket", "BRK-001", 8.0), "")
        .unwrap();
    let theirs = store
        .get("items/p1.json")
        .unwrap()
        .unwrap()
        .replace("\"Bracket\"", "\"Bracket of Bob\"");
    type Move = fn(&mut Vault<Meddled>) -> Result<(), Error>;
    let moves: [Move; 2] = [
        |v| v.promote(&alice(), "p1", None, false).map(drop),
        |v| v.promote_iteration(&alice(), "p1", "A.1").map(drop),
    ];
    let before = store.get("items/p1.json").unwrap().unwrap();
    for step in moves {
        store.put("items/p1.json", &before).unwrap();
        let mut mine = Vault::open(Meddled {
            inner: store.clone(),
            meanwhile: Some(theirs.clone()),
        })
        .unwrap();
        assert!(matches!(step(&mut mine), Err(Error::Changed(_))));
        assert_eq!(store.get("items/p1.json").unwrap().unwrap(), theirs);
        // Tried again, it starts from what is there now.
        step(&mut mine).unwrap();
        assert_eq!(v.item("p1").unwrap().unwrap().name, "Bracket of Bob");
    }
}
