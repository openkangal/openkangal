// SPDX-License-Identifier: AGPL-3.0-or-later
//! The working folder of a vault order (docs/design/vault.md, "Working
//! folders") is there before anything is stored or locked, and an order
//! whose folder cannot be made does nothing.

use super::vault_tests::{dialog, pick, product_in_a_vault, status_of, Fx, VAULT, WORK};
use crate::common::products::{saved_parts, Disk};

#[test]
fn a_folder_that_cannot_be_made_stops_the_save_before_the_vault_takes_anything() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    ws.set_vault_user("alice", None);
    dialog(&mut ws, &mut disk, "vault_new", |ws| {
        ws.set_field_text("f_vd_directory", VAULT)
    });
    disk.refused = Some(WORK.into());
    let before = disk.files.len();
    let note = dialog(&mut ws, &mut disk, "vault_save", |_| {});
    assert!(note.contains("Nothing was done"), "{note}");
    assert!(note.contains(WORK), "{note}");
    assert!(ws.vault_search("", None).is_empty());
    assert_eq!(disk.files.len(), before);

    // Once it can be made, the same step works.
    disk.refused = None;
    let note = dialog(&mut ws, &mut disk, "vault_save", |_| {});
    assert!(note.starts_with("1 document(s) saved"), "{note}");
    assert_eq!(disk.folders, [WORK]);
    assert_eq!(disk.files.len(), before + 1);
}

#[test]
fn a_folder_that_cannot_be_made_leaves_no_lock_and_no_new_iteration() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    let other = "/elsewhere";
    disk.refused = Some(other.into());
    let check_out = |ws: &mut crate::workspace::Workspace| {
        pick(ws, "f_vd_items", "Bolt");
        ws.set_field_text("f_vd_folder", other);
    };
    let note = dialog(&mut ws, &mut disk, "vault_check_out", check_out);
    assert!(note.contains("Nothing was done"), "{note}");
    assert_eq!(status_of(&mut ws, "Bolt").lock, None);

    disk.refused = None;
    dialog(&mut ws, &mut disk, "vault_check_out", check_out);
    assert!(status_of(&mut ws, "Bolt").mine);
    assert!(disk.files.contains_key("/elsewhere/Bolt.kpart"));

    // The folder of the working file is gone at the check in.
    disk.refused = Some(other.into());
    let note = dialog(&mut ws, &mut disk, "vault_check_in", |_| {});
    assert!(note.contains("Nothing was done"), "{note}");
    assert!(status_of(&mut ws, "Bolt").mine, "still checked out");
}
