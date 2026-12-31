// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of file management (docs/design/file-management.md): Save
//! Management and Send To Directory on a product of three parts (the bolt
//! twice), made by clicks, and a read-only file opened through File > Open.

use super::assembly_tests::{product_by_clicks, saved_parts};
use super::tests::{harness_with, menu, press};
use crate::files::MemoryFiles;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Node;
use serde_json::Value;

/// Types `text` into the last text box of the open dialog (Directory in
/// both dialogs) with a click and the keyboard text events, then clicks the
/// row's label: the box reports its text when it loses focus (Enter would
/// also confirm the dialog).
fn type_into_directory(h: &mut egui_kittest::Harness<'static, super::App>, text: &str) {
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
    let label = h.get_by_label("Directory").rect().center();
    super::tests::click_at(h, label);
    h.run_steps(3);
}

/// The cell `text` of the dialog's table.
fn cell<'t>(h: &'t egui_kittest::Harness<'static, super::App>, text: &'t str) -> Node<'t> {
    let rect = h.state().dialog_rect;
    let mut cells = h.get_all_by_label(text);
    let inside = cells.find(|n| rect.contains_rect(n.rect()));
    inside.unwrap_or_else(|| panic!("{text} in the dialog"))
}

#[test]
fn save_management_saves_a_product_into_a_new_directory_and_send_to_copies_it_with_its_parts() {
    let files = MemoryFiles::default();
    saved_parts(&files);
    let mut h = harness_with(files.clone());
    product_by_clicks(&mut h, &files, &["Bracket", "Shaft", "Bolt", "Bolt"]);
    assert!(h.state().session.is_product());

    // File > Save Management: the product is new, the parts are unchanged.
    menu(&mut h, "File", "Save Management...");
    assert_eq!(h.state().session.active_id(), Some("save_management"));
    h.get_by_label("Save Management");
    cell(&h, "Bracket");
    cell(&h, "Unmodified");
    // Click the product's row, give the directory, OK.
    cell(&h, "New");
    cell(&h, "Product1").click();
    h.run_steps(3);
    type_into_directory(&mut h, "/release");
    h.run_steps(5);
    let boxes: Vec<String> = h
        .get_all_by_role(eframe::egui::Role::TextInput)
        .map(|n| format!("{:?} {:?}", n.rect(), n.accesskit_node().value()))
        .collect();
    assert_eq!(
        h.state().session.field_text("f_sm_directory"),
        "/release",
        "dialog {:?} boxes {boxes:?} name {:?}",
        h.state().dialog_rect,
        h.state().session.field_text("f_sm_name")
    );
    press(&mut h, "OK");
    h.run_steps(10);
    assert_eq!(h.state().session.error, None);
    let stored = files.files.borrow();
    let product = stored
        .get("/release/Product1.kproduct")
        .unwrap_or_else(|| {
            panic!(
                "the product went to the chosen directory: {:?}",
                stored.keys()
            )
        })
        .clone();
    drop(stored);
    let file: Value = serde_json::from_str(&product).unwrap();
    assert_eq!(file["document"]["documents"].as_array().unwrap().len(), 3);
    assert_eq!(
        h.state().session.location.as_deref(),
        Some("/release/Product1.kproduct")
    );

    // File > Send To Directory: the product and its three parts.
    menu(&mut h, "File", "Send To Directory...");
    assert_eq!(h.state().session.active_id(), Some("send_to_directory"));
    h.get_by_label("Send To Directory");
    type_into_directory(&mut h, "/ship");
    press(&mut h, "OK");
    h.run_steps(10);
    assert_eq!(h.state().session.error, None);
    let stored = files.files.borrow();
    for name in [
        "Product1.kproduct",
        "Bracket.kpart",
        "Shaft.kpart",
        "Bolt.kpart",
    ] {
        assert!(
            stored.contains_key(&format!("/release/ship/{name}")),
            "{name} in {:?}",
            stored.keys()
        );
    }
    // The open product stays where it was saved.
    drop(stored);
    assert_eq!(
        h.state().session.location.as_deref(),
        Some("/release/Product1.kproduct")
    );
}

#[test]
fn a_read_only_file_opens_read_only_and_the_pad_button_says_why() {
    let files = MemoryFiles::default();
    saved_parts(&files);
    *files.stored.borrow_mut() = files.files.borrow().get("/work/Bracket.kpart").cloned();
    *files.open_location.borrow_mut() = Some("/work/Bracket.kpart".into());
    files
        .read_only
        .borrow_mut()
        .push("/work/Bracket.kpart".into());
    let mut h = harness_with(files);
    press(&mut h, "Open...");
    h.run_steps(30);
    let s = &h.state().session;
    assert_eq!(s.read_only(), Some("read_only_file"));
    assert!(!s.enabled("pad"));
    assert!(s.enabled("fit_all"));
    // Save is greyed, Save As is not: a copy can be saved.
    assert!(!s.enabled("save"));
    assert!(s.enabled("save_as"));
}
