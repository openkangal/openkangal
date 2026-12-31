// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI test of the local folder vault (docs/design/vault.md): a product of
//! three parts is put into a new vault through the Data menu and its
//! dialogs, then checked out and checked in again, by clicks.

use super::assembly_tests::{product_by_clicks, saved_parts};
use super::tests::{harness_with, press};
use crate::files::MemoryFiles;
use egui_kittest::kittest::Queryable as _;

/// Types `text` into the dialog's last text box, then clicks `label` (the
/// box reports its text when it loses focus).
fn type_into_last_box(h: &mut egui_kittest::Harness<'static, super::App>, text: &str, label: &str) {
    let rect = h.state().dialog_rect;
    let at = h
        .get_all_by_role(eframe::egui::Role::TextInput)
        .filter(|n| rect.contains_rect(n.rect()))
        .map(|n| n.rect().center())
        .last()
        .expect("a text box in the dialog");
    super::tests::click_at(h, at);
    h.run_steps(2);
    h.event(eframe::egui::Event::Text(text.into()));
    h.run_steps(2);
    let at = h.get_by_label(label).rect().center();
    super::tests::click_at(h, at);
    h.run_steps(3);
}

/// Chooses `entry` of the menu Data. With a vault open its toolbar has a
/// button of the same name; the menu lies over it.
fn data_menu(h: &mut egui_kittest::Harness<'static, super::App>, entry: &str) {
    press(h, "Data");
    let row = h.get_all_by_label(entry).last();
    row.expect("a row of the menu").click();
    h.run_steps(3);
}

#[test]
fn a_product_goes_into_a_new_vault_and_is_checked_out_and_in_through_the_data_menu() {
    let files = MemoryFiles::default();
    saved_parts(&files);
    let mut h = harness_with(files.clone());
    product_by_clicks(&mut h, &files, &["Bracket", "Shaft", "Bolt"]);
    assert!(h.state().session.is_product());
    assert!(!h.state().session.vault_open());

    // Data > New Vault: the folder is made and opened.
    data_menu(&mut h, "New Vault...");
    assert_eq!(h.state().session.active_id(), Some("vault_new"));
    type_into_last_box(&mut h, "/vaults/main", "Vault folder");
    press(&mut h, "OK");
    h.run_steps(10);
    assert_eq!(h.state().session.error, None);
    assert!(h.state().session.vault_open());
    assert!(files.vaults.borrow().contains_key("/vaults/main"));

    // Data > Save to Vault: the product and its parts, parts first.
    data_menu(&mut h, "Save to Vault...");
    assert_eq!(h.state().session.active_id(), Some("vault_save"));
    press(&mut h, "OK");
    h.run_steps(10);
    assert_eq!(h.state().session.error, None);
    let items = h.state_mut().session.vault_search("", None);
    assert_eq!(items.len(), 4, "{items:?}");
    assert!(items.iter().all(|i| i.label == "A.1"));

    // The product is checked in: its Pad-like commands are off, Check Out is on.
    data_menu(&mut h, "Check Out...");
    assert_eq!(h.state().session.active_id(), Some("vault_check_out"));
    // The item row of the dialog (the document tab has the bare name).
    h.get_by_label_contains("Product1  -").click();
    h.run_steps(3);
    press(&mut h, "OK");
    h.run_steps(10);
    assert_eq!(h.state().session.error, None);
    let items = h.state_mut().session.vault_search("Product1", None);
    assert!(items[0].mine, "{items:?}");

    // Data > Check In: a changed product makes no new iteration unless
    // something changed; the lock goes either way.
    data_menu(&mut h, "Check In...");
    assert_eq!(h.state().session.active_id(), Some("vault_check_in"));
    press(&mut h, "OK");
    h.run_steps(10);
    assert_eq!(h.state().session.error, None);
    let items = h.state_mut().session.vault_search("Product1", None);
    assert!(!items[0].mine && items[0].lock.is_none(), "{items:?}");
}
