// SPDX-License-Identifier: AGPL-3.0-or-later
//! The local folder vault through its dialogs (docs/design/vault.md): a
//! product of three parts saved, checked out, changed, checked in, promoted,
//! released and revised, with a second user on the same folder.

use crate::command::FieldValue;
use crate::common::products::{insert, saved_parts, Disk};
use crate::vault_bridge::{RO_CHECKED_IN, RO_FROZEN, RO_OTHER, RO_RELEASED};
use crate::workspace::{DocumentId, Workspace};
use serde_json::Value;

pub(crate) const VAULT: &str = "/vaults/main";
pub(crate) const WORK: &str = "/vaults/main/work";

/// Picks the row of list `key` whose text starts with `name`.
pub(crate) fn pick(ws: &mut Workspace, key: &str, name: &str) {
    let rows = ws.list_rows(key);
    let texts: Vec<String> = rows.iter().map(|r| ws.list_row_text(r)).collect();
    let i = texts
        .iter()
        .position(|t| t.starts_with(name))
        .unwrap_or_else(|| panic!("no row {name} in {texts:?}"));
    ws.set_field(
        key,
        FieldValue::List {
            rows: rows.len(),
            selected: Some(i),
        },
    );
}

pub(crate) fn texts(ws: &Workspace, key: &str) -> Vec<String> {
    ws.list_rows(key)
        .iter()
        .map(|r| ws.list_row_text(r))
        .collect()
}

/// Runs command `id`, lets `fill` use its dialog, clicks OK and plays the
/// front end; the note the vault left.
pub(crate) fn dialog(
    ws: &mut Workspace,
    disk: &mut Disk,
    id: &str,
    fill: impl FnOnce(&mut Workspace),
) -> String {
    assert!(ws.run(id), "{id} did not start: {:?}", ws.error);
    disk.serve(ws);
    fill(ws);
    ws.ok();
    assert_eq!(ws.error, None, "{id}");
    disk.serve(ws);
    ws.status_text.clone().unwrap_or_default()
}

pub(crate) struct Fx {
    pub ws: Workspace,
    pub disk: Disk,
    pub product: DocumentId,
}

/// A product of Bracket, Shaft and Bolt, a vault made and the lot saved to it.
pub(crate) fn product_in_a_vault() -> Fx {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let product = ws.active_document().unwrap();
    insert(
        &mut ws,
        &disk,
        &[
            "/work/parts/Bracket.kpart",
            "/work/parts/Shaft.kpart",
            "/work/parts/Bolt.kpart",
        ],
    );
    ws.set_vault_user("alice", None);
    dialog(&mut ws, &mut disk, "vault_new", |ws| {
        ws.set_field_text("f_vd_directory", VAULT)
    });
    assert!(ws.vault_open());
    let note = dialog(&mut ws, &mut disk, "vault_save", |ws| {
        assert_eq!(texts(ws, "f_vd_docs").len(), 4);
        ws.set_field_text("f_vd_comment", "first");
    });
    assert!(note.starts_with("4 document(s) saved"), "{note}");
    Fx { ws, disk, product }
}

fn read_file(disk: &Disk, path: &str) -> Value {
    serde_json::from_str(&disk.files[path]).unwrap_or_else(|e| panic!("{path}: {e}"))
}

pub(crate) fn status_of(ws: &mut Workspace, name: &str) -> crate::vault_bridge::DocStatus {
    let d = ws
        .vault_documents()
        .into_iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no open document {name}"));
    d.status
        .unwrap_or_else(|| panic!("{name} is not in the vault"))
}

pub(crate) fn open_as(disk: &mut Disk, user: &str) -> Workspace {
    let mut ws = Workspace::new();
    ws.set_vault_user(user, None);
    dialog(&mut ws, disk, "vault_open", |ws| {
        ws.set_field_text("f_vd_directory", VAULT)
    });
    assert!(ws.vault_open());
    ws
}

#[test]
fn vault_commands_need_a_vault_and_new_vault_makes_and_reopens_one() {
    let mut disk = Disk::new();
    let mut ws = Workspace::new();
    assert!(ws.enabled("vault_new") && ws.enabled("vault_open"));
    for id in [
        "vault_save",
        "vault_check_out",
        "vault_promote",
        "vault_history",
    ] {
        assert!(!ws.enabled(id), "{id} needs a vault");
    }
    // An empty folder name is refused in the dialog, not carried out.
    assert!(ws.run("vault_new"));
    ws.ok();
    assert_eq!(ws.error, Some("err_vault_directory"));
    ws.cancel();
    ws.error = None;
    dialog(&mut ws, &mut disk, "vault_new", |ws| {
        ws.set_field_text("f_vd_directory", VAULT)
    });
    assert!(ws.vault_open());
    assert_eq!(ws.vault_info(), Some(("main".into(), false)));
    assert!(ws.enabled("vault_save") && ws.enabled("vault_promote"));
    assert!(disk.vaults[VAULT].keys().contains(&"vault.json".to_owned()));
    // A second New in the same folder finds a vault there.
    let note = dialog(&mut ws, &mut disk, "vault_new", |ws| {
        ws.set_field_text("f_vd_directory", VAULT)
    });
    assert!(note.contains("a vault here already"), "{note}");
    // Open finds it again from another workspace; a folder with none is refused.
    let mut other = open_as(&mut disk, "bob");
    assert_eq!(other.vault_search("", None).len(), 0);
    let note = dialog(&mut other, &mut disk, "vault_open", |ws| {
        ws.set_field_text("f_vd_directory", "/nowhere")
    });
    assert!(note.contains("not a folder"), "{note}");
}

#[test]
fn save_to_vault_takes_a_product_and_its_parts_along_children_first() {
    let Fx {
        mut ws,
        disk,
        product,
    } = product_in_a_vault();
    let items = ws.vault_search("", None);
    assert_eq!(items.len(), 4);
    let kinds: Vec<_> = items.iter().map(|i| (i.name.as_str(), i.kind)).collect();
    assert!(kinds.contains(&("Product1", "product")));
    assert!(kinds.contains(&("Bracket", "part")));
    // The working copies are in the work folder; the product's links name
    // the iterations of the parts it was saved against: the parts went first.
    let file = read_file(&disk, &format!("{WORK}/Product1.kproduct"));
    assert_eq!(file["revision"]["label"], "A.1");
    assert_eq!(file["revision"]["comment"], "first");
    let links = file["document"]["documents"].as_array().unwrap();
    assert_eq!(links.len(), 3);
    for l in links {
        assert_eq!(l["revision"]["label"], "A.1", "{l}");
        assert!(l.get("path").is_none(), "no path hint in the vault: {l}");
    }
    // Every document of it is checked in: read-only until checked out.
    for name in ["Product1", "Bracket", "Shaft", "Bolt"] {
        let st = status_of(&mut ws, name);
        assert_eq!((st.label.as_str(), st.mine), ("A.1", false), "{name}");
        assert_eq!(st.lock, None);
    }
    assert_eq!(
        ws.document(product).unwrap().read_only(),
        Some(RO_CHECKED_IN)
    );
    assert!(!ws.document(product).unwrap().enabled("pad"));
    assert!(ws.document(product).unwrap().enabled("vault_check_out"));
    assert_eq!(
        ws.vault_status_line(product).as_deref(),
        Some("A.1 \u{b7} In Work")
    );
    // Saving the same documents again finds nothing new to save.
    let mut disk = disk;
    let note = dialog(&mut ws, &mut disk, "vault_save", |ws| {
        assert!(texts(ws, "f_vd_docs").is_empty());
    });
    assert!(!note.contains("Err"), "{note}");
}

#[test]
fn check_out_check_in_and_undo_follow_the_lock() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    let mut bob = open_as(&mut disk, "bob");
    // Check Out of the product: a working copy to change.
    let note = dialog(&mut ws, &mut disk, "vault_check_out", |ws| {
        assert!(texts(ws, "f_vd_items")[0].contains("Bolt"));
        pick(ws, "f_vd_items", "Product1");
    });
    assert!(note.contains("checked out"), "{note}");
    let product = ws.active_document().unwrap();
    let path = format!("{WORK}/Product1.kproduct");
    assert_eq!(
        ws.document(product).unwrap().location.as_deref(),
        Some(path.as_str())
    );
    let st = status_of(&mut ws, "Product1");
    assert!(st.mine && st.lock.as_deref() == Some("alice"), "{st:?}");
    assert_eq!(ws.document(product).unwrap().read_only(), None);
    // Bob sees the lock, and cannot take it.
    let note = dialog(&mut bob, &mut disk, "vault_check_out", |ws| {
        let rows = texts(ws, "f_vd_items");
        assert!(
            rows.iter()
                .any(|r| r.starts_with("Product1") && r.contains("checked out by alice")),
            "{rows:?}"
        );
        pick(ws, "f_vd_items", "Product1");
    });
    assert!(note.contains("checked out by alice"), "{note}");
    // Change the product and check it in.
    assert!(ws.run("properties"));
    ws.set_field_text("f_prop_part_number", "ASM-9");
    ws.ok();
    assert_eq!(ws.error, None);
    assert!(ws.document(product).unwrap().cx.doc.is_modified());
    let note = dialog(&mut ws, &mut disk, "vault_check_in", |ws| {
        assert_eq!(texts(ws, "f_vd_docs").len(), 1);
        ws.set_field_text("f_vd_comment", "part number");
    });
    assert!(note.contains("A.2"), "{note}");
    assert_eq!(status_of(&mut ws, "Product1").label, "A.2");
    assert_eq!(status_of(&mut ws, "Product1").lock, None);
    assert_eq!(
        ws.document(product).unwrap().read_only(),
        Some(RO_CHECKED_IN)
    );
    let file = read_file(&disk, &path);
    assert_eq!(file["revision"]["label"], "A.2");
    assert_eq!(file["document"]["part_number"], "ASM-9");
    // Checking in again with nothing changed makes no iteration; Bob can now
    // take the lock the product is free.
    let note = dialog(&mut bob, &mut disk, "vault_check_out", |ws| {
        pick(ws, "f_vd_items", "Product1")
    });
    assert!(note.contains("A.2 checked out"), "{note}");
    let bp = bob.active_document().unwrap();
    assert_eq!(bob.document(bp).unwrap().read_only(), None);
    // Alice's copy of it is now read-only for another's check out.
    ws.run("vault_history");
    disk.serve(&mut ws);
    ws.cancel();
    assert_eq!(status_of(&mut ws, "Product1").lock.as_deref(), Some("bob"));
    assert_eq!(ws.document(product).unwrap().read_only(), Some(RO_OTHER));
    // Undo Check Out throws Bob's changes away and gives the lock back.
    assert!(bob.run("properties"));
    bob.set_field_text("f_prop_part_number", "BOB-1");
    bob.ok();
    assert!(bob.document(bp).unwrap().cx.doc.is_modified());
    dialog(&mut bob, &mut disk, "vault_undo_check_out", |ws| {
        assert_eq!(texts(ws, "f_vd_docs").len(), 1);
    });
    let bp = bob.active_document().unwrap();
    assert_eq!(
        bob.document(bp)
            .unwrap()
            .cx
            .doc
            .state
            .properties
            .part_number
            .clone(),
        Some("ASM-9".to_owned())
    );
    assert_eq!(status_of(&mut bob, "Product1").lock, None);
    assert_eq!(bob.document(bp).unwrap().read_only(), Some(RO_CHECKED_IN));
}

#[test]
fn lifecycle_promote_demote_revise_through_the_dialogs() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    // Freeze the Bracket: it opens read-only, frozen.
    let note = dialog(&mut ws, &mut disk, "vault_promote", |ws| {
        pick(ws, "f_vd_items", "Bracket")
    });
    assert!(note.contains("in_work -> frozen"), "{note}");
    assert_eq!(
        status_of(&mut ws, "Bracket").state,
        kangal_vault::State::Frozen
    );
    let bracket = ws
        .vault_documents()
        .iter()
        .find(|d| d.name == "Bracket")
        .unwrap()
        .doc;
    assert_eq!(ws.document(bracket).unwrap().read_only(), Some(RO_FROZEN));
    // A frozen revision cannot be checked out, but can go back.
    let note = dialog(&mut ws, &mut disk, "vault_check_out", |ws| {
        pick(ws, "f_vd_items", "Bracket")
    });
    assert!(note.contains("frozen"), "{note}");
    dialog(&mut ws, &mut disk, "vault_demote", |ws| {
        pick(ws, "f_vd_items", "Bracket")
    });
    assert_eq!(
        status_of(&mut ws, "Bracket").state,
        kangal_vault::State::InWork
    );
    // Releasing the product needs its parts released: the dialog lists them.
    dialog(&mut ws, &mut disk, "vault_promote", |ws| {
        pick(ws, "f_vd_items", "Product1")
    });
    let product = ws
        .vault_documents()
        .iter()
        .find(|d| d.name == "Product1")
        .unwrap()
        .doc;
    assert_eq!(ws.document(product).unwrap().read_only(), Some(RO_FROZEN));
    let note = dialog(&mut ws, &mut disk, "vault_promote", |ws| {
        pick(ws, "f_vd_items", "Product1")
    });
    assert!(
        note.contains("Release needs every linked document Released"),
        "{note}"
    );
    assert!(note.contains("Bracket"), "{note}");
    // "Promote them too": the parts go Frozen and Released first.
    assert!(ws.run("vault_promote"));
    disk.serve(&mut ws);
    pick(&mut ws, "f_vd_items", "Product1");
    disk.serve(&mut ws);
    let blockers = texts(&ws, "f_vd_blockers");
    assert_eq!(blockers.len(), 3, "{blockers:?}");
    assert!(blockers[0].contains("In Work"), "{blockers:?}");
    ws.set_field("f_vd_with_links", FieldValue::Bool(true));
    ws.ok();
    disk.serve(&mut ws);
    for n in ["Product1", "Bracket", "Shaft", "Bolt"] {
        assert_eq!(
            status_of(&mut ws, n).state,
            kangal_vault::State::Released,
            "{n}"
        );
    }
    assert_eq!(ws.document(product).unwrap().read_only(), Some(RO_RELEASED));
    // Revise the released product: B.1, checked out, In Work.
    let note = dialog(&mut ws, &mut disk, "vault_revise", |ws| {
        pick(ws, "f_vd_items", "Product1")
    });
    assert!(note.contains("B.1"), "{note}");
    let st = status_of(&mut ws, "Product1");
    assert_eq!((st.label.as_str(), st.mine), ("B.1", true));
    assert_eq!(st.state, kangal_vault::State::InWork);
    let file = read_file(&disk, &format!("{WORK}/Product1.kproduct"));
    assert_eq!(file["revision"]["label"], "B.1");
    // The released revision is still there.
    let item = ws.vault_search("Product1", None).remove(0);
    let ins = ws.vault_inspect_item(&item.id).unwrap();
    let labels: Vec<_> = ins.history.iter().map(|h| h.label.as_str()).collect();
    assert_eq!(labels, ["B.1", "A.1"]);
    assert_eq!(ins.history[1].state, kangal_vault::State::Released);
}

#[test]
fn where_used_impact_history_and_compare_dialogs_show_the_vault() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    // Where Used of the Bolt names the product; Impact too, with its state.
    assert!(ws.run("vault_where_used"));
    pick(&mut ws, "f_vd_items", "Bolt");
    disk.serve(&mut ws);
    let used = texts(&ws, "f_vd_used");
    assert_eq!(used.len(), 1, "{used:?}");
    assert!(
        used[0].starts_with("Product1") && used[0].contains("uses A.1"),
        "{used:?}"
    );
    ws.cancel();
    assert!(ws.run("vault_impact"));
    pick(&mut ws, "f_vd_items", "Shaft");
    disk.serve(&mut ws);
    assert!(texts(&ws, "f_vd_impact")[0].starts_with("Product1"));
    ws.cancel();
    // A part changed in a new check-in: History lists both iterations.
    dialog(&mut ws, &mut disk, "vault_check_out", |ws| {
        pick(ws, "f_vd_items", "Product1")
    });
    assert!(ws.run("properties"));
    ws.set_field_text("f_prop_part_number", "ASM-9");
    ws.ok();
    dialog(&mut ws, &mut disk, "vault_check_in", |ws| {
        ws.set_field_text("f_vd_comment", "number")
    });
    assert!(ws.run("vault_history"));
    pick(&mut ws, "f_vd_items", "Product1");
    disk.serve(&mut ws);
    let history = texts(&ws, "f_vd_history");
    assert_eq!(history.len(), 2, "{history:?}");
    assert!(
        history[0].starts_with("A.2")
            && history[0].contains("alice")
            && history[0].contains("number"),
        "{history:?}"
    );
    assert!(history[1].starts_with("A.1") && history[1].contains("first"));
    ws.cancel();
    // Compare A.1 with the open document: the part number changed.
    assert!(ws.run("vault_compare"));
    pick(&mut ws, "f_vd_items", "Product1");
    disk.serve(&mut ws);
    ws.set_field(
        "f_vd_from",
        FieldValue::List {
            rows: 2,
            selected: Some(1),
        },
    );
    ws.set_field(
        "f_vd_to",
        FieldValue::List {
            rows: 3,
            selected: Some(0),
        },
    );
    ws.press("f_vd_compare");
    disk.serve(&mut ws);
    let changes = texts(&ws, "f_vd_changes");
    assert!(
        changes.iter().any(|c| c.contains("part_number")),
        "{changes:?}"
    );
    ws.cancel();
    // Promote iteration: A.1 becomes the newest again, history stays.
    assert!(ws.run("vault_history"));
    pick(&mut ws, "f_vd_items", "Product1");
    disk.serve(&mut ws);
    ws.set_field(
        "f_vd_history",
        FieldValue::List {
            rows: 2,
            selected: Some(1),
        },
    );
    ws.press("f_vd_promote_iteration");
    disk.serve(&mut ws);
    assert_eq!(texts(&ws, "f_vd_history").len(), 3);
    assert!(texts(&ws, "f_vd_history")[0].starts_with("A.3"));
    ws.cancel();
}

#[test]
fn open_from_vault_by_rule_opens_read_only_copies() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    let mut bob = open_as(&mut disk, "bob");
    assert_eq!(bob.documents().len(), 1, "only the start part");
    let note = dialog(&mut bob, &mut disk, "vault_open_item", |ws| {
        pick(ws, "f_vd_items", "Product1");
        ws.set_field(
            "f_vd_rule",
            FieldValue::Choice {
                options: &kangal_vault::Rule::KEYS,
                selected: 0,
            },
        );
    });
    assert!(note.contains("opened read-only"), "{note}");
    // The product and, found beside it, its three parts.
    disk.serve(&mut bob);
    let docs: Vec<String> = bob.documents().iter().map(|d| d.name.clone()).collect();
    assert!(docs.contains(&"Product1".to_owned()), "{docs:?}");
    for d in bob.vault_documents() {
        if let Some(st) = d.status {
            assert_eq!(st.label, "A.1", "{}", d.name);
            let s = bob.document(d.doc).unwrap();
            assert_eq!(s.read_only(), Some(RO_CHECKED_IN), "{}", d.name);
            assert!(!s.enabled("pad"));
        }
    }
    assert!(
        bob.vault_documents()
            .iter()
            .filter(|d| d.status.is_some())
            .count()
            >= 1
    );
    // "Latest released" finds nothing while nothing is released.
    let note = dialog(&mut ws, &mut disk, "vault_open_item", |ws| {
        pick(ws, "f_vd_items", "Bolt");
        ws.set_field(
            "f_vd_rule",
            FieldValue::Choice {
                options: &kangal_vault::Rule::KEYS,
                selected: 2,
            },
        );
    });
    assert!(note.contains("no iteration for that rule"), "{note}");
}

#[test]
fn agents_check_in_but_cannot_release_through_the_dialogs() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    ws.set_vault_agent(Some("agent-client"));
    // An agent may Freeze ...
    let note = dialog(&mut ws, &mut disk, "vault_promote", |ws| {
        pick(ws, "f_vd_items", "Bolt")
    });
    assert!(note.contains("in_work -> frozen"), "{note}");
    // ... but not Release.
    let note = dialog(&mut ws, &mut disk, "vault_promote", |ws| {
        pick(ws, "f_vd_items", "Bolt")
    });
    assert!(
        note.contains("only a person may make a revision released"),
        "{note}"
    );
    assert_eq!(
        status_of(&mut ws, "Bolt").state,
        kangal_vault::State::Frozen
    );
    // A person allows it in the Promote dialog; an agent cannot. The OK
    // that changes the setting promotes nothing.
    let note = dialog(&mut ws, &mut disk, "vault_promote", |ws| {
        pick(ws, "f_vd_items", "Bolt");
        ws.set_field("f_vd_agents", FieldValue::Bool(true));
    });
    assert!(note.contains("only a person"), "{note}");
    ws.set_vault_agent(None);
    dialog(&mut ws, &mut disk, "vault_promote", |ws| {
        pick(ws, "f_vd_items", "Bolt");
        ws.set_field("f_vd_agents", FieldValue::Bool(true));
    });
    assert_eq!(ws.vault_info(), Some(("main".into(), true)));
    assert_eq!(
        status_of(&mut ws, "Bolt").state,
        kangal_vault::State::Frozen
    );
    ws.set_vault_agent(Some("agent-client"));
    let note = dialog(&mut ws, &mut disk, "vault_promote", |ws| {
        pick(ws, "f_vd_items", "Bolt")
    });
    assert!(!note.contains("only a person"), "{note}");
    assert_eq!(
        status_of(&mut ws, "Bolt").state,
        kangal_vault::State::Released
    );
    // Without the setting an agent makes nothing Obsolete either.
    ws.set_vault_agent(None);
    dialog(&mut ws, &mut disk, "vault_promote", |ws| {
        pick(ws, "f_vd_items", "Bolt");
        ws.set_field("f_vd_agents", FieldValue::Bool(false));
    });
    ws.set_vault_agent(Some("agent-client"));
    let note = dialog(&mut ws, &mut disk, "vault_promote", |ws| {
        pick(ws, "f_vd_items", "Bolt")
    });
    assert!(
        note.contains("only a person may make a revision obsolete"),
        "{note}"
    );
    assert_eq!(
        status_of(&mut ws, "Bolt").state,
        kangal_vault::State::Released
    );
    // Every event the agent made says so.
    let mut v = kangal_vault::Vault::open(disk.vaults[VAULT].clone()).unwrap();
    let events = v.events(None).unwrap();
    assert!(events
        .iter()
        .any(|e| e.action == "promote" && e.agent.as_deref() == Some("agent-client")));
    assert!(events
        .iter()
        .any(|e| e.action == "save_to_vault" && e.agent.is_none()));
}

#[test]
fn a_vault_document_is_read_only_until_checked_out_by_you_and_pins_show_newer_revisions() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    // The Shaft gets a second iteration; the product still pins the first.
    dialog(&mut ws, &mut disk, "vault_check_out", |ws| {
        pick(ws, "f_vd_items", "Shaft")
    });
    let shaft = ws
        .vault_documents()
        .iter()
        .find(|d| d.name == "Shaft")
        .unwrap()
        .doc;
    ws.activate_document(shaft);
    assert!(ws.run("properties"));
    ws.set_field_text("f_prop_part_number", "SHF-2");
    ws.ok();
    dialog(&mut ws, &mut disk, "vault_check_in", |ws| {
        ws.set_field_text("f_vd_comment", "number")
    });
    let product = ws
        .vault_documents()
        .iter()
        .find(|d| d.name == "Product1")
        .unwrap()
        .doc;
    let st = ws.vault_status(product).unwrap();
    assert_eq!(
        st.newer,
        [("Shaft".to_owned(), "A.1".to_owned(), "A.2".to_owned())]
    );
    // Check out the product and check it in again, pinning the newest.
    dialog(&mut ws, &mut disk, "vault_check_out", |ws| {
        pick(ws, "f_vd_items", "Product1")
    });
    let note = dialog(&mut ws, &mut disk, "vault_check_in", |ws| {
        ws.set_field("f_vd_repin", FieldValue::Bool(true));
    });
    assert!(note.contains("A.2"), "{note}");
    let product = ws
        .vault_documents()
        .iter()
        .find(|d| d.name == "Product1")
        .unwrap()
        .doc;
    assert!(ws.vault_status(product).unwrap().newer.is_empty());
    let file = read_file(&disk, &format!("{WORK}/Product1.kproduct"));
    let pins: Vec<_> = file["document"]["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["name"].as_str().unwrap().to_owned(),
                l["revision"]["label"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert!(pins.contains(&("Shaft".into(), "A.2".into())), "{pins:?}");
    assert!(pins.contains(&("Bolt".into(), "A.1".into())), "{pins:?}");
}
