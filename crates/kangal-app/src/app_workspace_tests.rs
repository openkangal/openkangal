// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of several documents (docs/design/workspace.md): the Window
//! menu, Ctrl+Tab, Close with the save question, the empty workspace and the
//! camera each document keeps.

use super::tests::{harness, menu, press, rectangle_sketch};
use super::App;
use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::workbench::WorkbenchId;

/// Opens `menu` and clicks the entry that shows `shortcut` (a menu entry
/// with a shortcut is labelled with both).
fn entry(h: &mut Harness<'static, App>, menu: &str, shortcut: &str) {
    press(h, menu);
    h.get_by_label_contains(shortcut).click();
    h.run_steps(3);
}

/// Part1 with a pad, Part2 empty and active.
fn two_documents(h: &mut Harness<'static, App>) {
    rectangle_sketch(h);
    press(h, "Finish Sketch");
    h.run_steps(60);
    press(h, "Pad");
    press(h, "OK");
    menu(h, "File", "New");
    h.run_steps(30);
}

#[test]
fn the_window_menu_lists_the_documents_and_activates_one() {
    let mut h = harness();
    two_documents(&mut h);
    assert_eq!(h.state().session.active_document(), Some(2));
    assert!(h.state().title.starts_with("Part2 - "));
    press(&mut h, "Window");
    // Both listed, Part1 marked as modified.
    h.get_by_label("1  Part1*");
    h.get_by_label("2  Part2");
    press(&mut h, "1  Part1*");
    h.run_steps(3);
    assert_eq!(h.state().session.active_document(), Some(1));
    assert!(h.state().title.starts_with("Part1* - "));
    assert_eq!(h.state().session.cx.build.shapes.len(), 1);
    // The tree shows the active document.
    h.get_by_label("Pad.1");
    entry(&mut h, "Window", "Ctrl+Tab");
    assert_eq!(h.state().session.active_document(), Some(2));
    assert!(h.query_by_label("Pad.1").is_none());
}

#[test]
fn ctrl_tab_cycles_the_documents() {
    let mut h = harness();
    two_documents(&mut h);
    menu(&mut h, "File", "New");
    assert_eq!(h.state().session.active_document(), Some(3));
    h.key_press_modifiers(Modifiers::COMMAND, Key::Tab);
    h.run_steps(3);
    assert_eq!(h.state().session.active_document(), Some(1));
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab);
    h.run_steps(3);
    assert_eq!(h.state().session.active_document(), Some(3));
}

#[test]
fn each_document_keeps_its_camera_and_workbench() {
    let mut h = harness();
    two_documents(&mut h);
    // Part2: into the Sketcher; the camera turns onto the plane.
    press(&mut h, "Sketch");
    press(&mut h, "xy plane");
    h.run_steps(60);
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Sketcher);
    let in_sketch = h.state().viewport.camera_target();
    h.state_mut().session.activate_document(1);
    h.run_steps(60);
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::PartDesign);
    let part1 = h.state().viewport.camera_target();
    // Move Part1's view, go to Part2 and back: each view is where it was.
    h.state_mut().session.run("view_top");
    h.run_steps(60);
    let part1_top = h.state().viewport.camera_target();
    h.state_mut().session.activate_document(2);
    h.run_steps(3);
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Sketcher);
    assert!(h.state().viewport.camera_target().distance(in_sketch) < 1e-9);
    h.state_mut().session.activate_document(1);
    h.run_steps(3);
    assert!(h.state().viewport.camera_target().distance(part1_top) < 1e-9);
    let _ = part1;
}

#[test]
fn close_with_unsaved_changes_asks_first() {
    let mut h = harness();
    two_documents(&mut h);
    h.state_mut().session.activate_document(1);
    h.run_steps(3);
    entry(&mut h, "File", "Ctrl+W");
    h.get_by_label("Part1 has been modified. Do you want to save it before closing?");
    press(&mut h, "Cancel");
    assert_eq!(h.state().session.documents().len(), 2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::W);
    h.run_steps(3);
    press(&mut h, "No");
    assert_eq!(h.state().session.documents().len(), 1);
    assert_eq!(h.state().session.active_document(), Some(2));
    assert!(h.state().title.starts_with("Part2 - "));
}

#[test]
fn closing_the_last_document_leaves_an_empty_workspace() {
    let mut h = harness();
    entry(&mut h, "File", "Ctrl+W");
    assert!(!h.state().session.has_document());
    assert_eq!(h.state().title, "OpenKangal");
    // No tree; only what works without a document.
    assert!(h.query_by_label("xy plane").is_none());
    assert!(h.query_by_label("PartBody").is_none());
    h.get_by_label("No document is open: create one with New or open a file");
    press(&mut h, "Window");
    h.get_by_label("No document is open");
    h.key_press(Key::Escape);
    h.run_steps(3);
    // The START toolbar's New makes a part again.
    assert!(h.state().session.enabled("new"));
    assert!(!h.state().session.enabled("sketch"));
    assert_eq!(
        h.query_all_by_label("New").count(),
        2,
        "quick access and START"
    );
    entry(&mut h, "File", "Ctrl+N");
    assert!(h.state().session.has_document());
    h.get_by_label("PartBody");
    assert!(h.state().title.starts_with("Part2 - "));
}
