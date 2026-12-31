// SPDX-License-Identifier: AGPL-3.0-or-later
//! Search, Baselines, Change Requests and Verify Vault through their dialogs,
//! the DATA toolbar, and opening what is checked out (docs/design/vault.md).

use crate::command::FieldValue;
use crate::toolbar_layout::Dock;
use crate::vault_tests::{dialog, open_as, pick, product_in_a_vault, status_of, texts, Fx, VAULT};
use crate::workspace::Workspace;
use kangal_vault::VaultStore as _;

fn choose(ws: &mut Workspace, key: &'static str, row: usize) {
    let rows = ws.list_rows(key).len();
    let selected = Some(row);
    ws.set_field(key, FieldValue::List { rows, selected });
}

/// Gives the Shaft another part number and checks it in.
fn change_shaft(ws: &mut Workspace, disk: &mut crate::common::products::Disk, number: &str) {
    dialog(ws, disk, "vault_check_out", |ws| {
        pick(ws, "f_vd_items", "Shaft")
    });
    assert!(ws.run("properties"));
    ws.set_field_text("f_prop_part_number", number);
    ws.ok();
    dialog(ws, disk, "vault_check_in", |_| {});
}

#[test]
fn search_finds_by_property_state_and_author() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    change_shaft(&mut ws, &mut disk, "SHF-77");
    assert!(ws.run("vault_search"));
    disk.serve(&mut ws);
    assert_eq!(texts(&ws, "f_vs_found").len(), 4);
    ws.set_field_text("f_vs_words", "shf-77");
    disk.serve(&mut ws);
    let found = texts(&ws, "f_vs_found");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("Shaft"));
    ws.set_field_text("f_vs_author", "bob");
    disk.serve(&mut ws);
    assert!(texts(&ws, "f_vs_found").is_empty());
    ws.set_field_text("f_vs_author", "ali");
    disk.serve(&mut ws);
    choose(&mut ws, "f_vs_found", 0);
    ws.press("f_vs_check_out");
    disk.serve(&mut ws);
    assert_eq!(ws.active_id(), None, "the dialog is done");
    assert!(status_of(&mut ws, "Shaft").mine);
}

#[test]
fn a_baseline_opens_the_product_as_it_was() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    let note = dialog(&mut ws, &mut disk, "vault_baselines", |ws| {
        pick(ws, "f_vs_item", "Product1");
        ws.set_field_text("f_vs_name", "Delivery");
    });
    assert!(note.contains("holds 4 document(s)"), "{note}");
    change_shaft(&mut ws, &mut disk, "SHF-2");
    assert_eq!(status_of(&mut ws, "Shaft").label, "A.2");
    // The Shaft open at A.2 gives way to the one of the baseline.
    assert!(ws.run("vault_baselines"));
    choose(&mut ws, "f_vs_baselines", 0);
    assert_eq!(texts(&ws, "f_vs_contents").len(), 4);
    ws.press("f_vs_open");
    disk.serve(&mut ws);
    assert_eq!(status_of(&mut ws, "Shaft").label, "A.1");
    assert_eq!(status_of(&mut ws, "Product1").label, "A.1");
    let product = ws.active_document().unwrap();
    let place = ws.document(product).unwrap().location.clone().unwrap();
    assert!(place.contains("Delivery.baseline"), "{place}");
    // The product shows that a newer Shaft exists.
    let status = ws.document(product).unwrap().cx.vault.status.clone();
    assert_eq!(status.unwrap().newer[0].0, "Shaft");
}

#[test]
fn checking_out_a_product_brings_its_open_parts_up_to_date() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    // Bob changes the Shaft; at Alice's it stands open at A.1.
    let mut bob = open_as(&mut disk, "bob");
    change_shaft(&mut bob, &mut disk, "SHF-9");
    assert_eq!(status_of(&mut ws, "Shaft").label, "A.1");
    dialog(&mut ws, &mut disk, "vault_check_out", |ws| {
        pick(ws, "f_vd_items", "Product1")
    });
    assert_eq!(status_of(&mut ws, "Shaft").label, "A.2");
    let front = ws.active_document().unwrap();
    assert!(ws.document(front).unwrap().is_product());
}

#[test]
fn an_item_checked_out_and_closed_opens_from_its_working_file() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    dialog(&mut ws, &mut disk, "vault_check_out", |ws| {
        pick(ws, "f_vd_items", "Bolt")
    });
    // The next day, in a new session.
    let mut ws = open_as(&mut disk, "alice");
    dialog(&mut ws, &mut disk, "vault_open_item", |ws| {
        pick(ws, "f_vd_items", "Bolt")
    });
    disk.serve(&mut ws);
    let status = status_of(&mut ws, "Bolt");
    assert!(status.mine, "{status:?}");
}

#[test]
fn a_change_request_is_decided_and_releases_its_items_together() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    dialog(&mut ws, &mut disk, "vault_changes", |ws| {
        for name in ["Bolt", "Shaft", "Bolt"] {
            pick(ws, "f_vs_item", name);
            ws.press("f_vs_add");
        }
        assert_eq!(texts(ws, "f_vs_affected").len(), 2);
        ws.set_field_text("f_vs_name", "C-1");
        ws.set_field_text("f_vd_comment", "thread too short");
    });
    assert!(ws.run("vault_changes"));
    choose(&mut ws, "f_vs_changes", 0);
    for state in ["Submitted", "Approved", "Implemented"] {
        ws.press("f_vs_move");
        disk.serve(&mut ws);
        let row = &texts(&ws, "f_vs_changes")[0];
        assert!(row.contains(state), "{row}");
    }
    assert!(texts(&ws, "f_vs_steps")
        .iter()
        .any(|t| t.starts_with("Implemented")));
    ws.cancel();
    for name in ["Bolt", "Shaft"] {
        assert_eq!(
            status_of(&mut ws, name).state,
            kangal_vault::State::Released,
            "{name}"
        );
    }
}

#[test]
fn verify_names_a_damaged_document() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    assert!(ws.run("vault_verify"));
    disk.serve(&mut ws);
    let result = texts(&ws, "f_vs_faults");
    assert!(result[0].contains('4'), "{result:?}");
    ws.cancel();
    let store = disk.vaults.get_mut(VAULT).unwrap();
    let objects = store.list("objects/").unwrap();
    store.delete(&objects[0]).unwrap();
    assert!(ws.run("vault_verify"));
    disk.serve(&mut ws);
    let result = texts(&ws, "f_vs_faults");
    assert_eq!(result.len(), 1);
    assert!(result[0].starts_with("Document missing"), "{result:?}");
}

#[test]
fn the_data_toolbar_is_there_while_a_vault_is_open() {
    let bar = |ws: &Workspace| {
        let bars = ws.dock_toolbars(Dock::Bottom);
        bars.iter().any(|t| t.name == "tb_data")
    };
    assert!(!bar(&Workspace::new()));
    let Fx { ws, .. } = product_in_a_vault();
    assert!(bar(&ws));
}
