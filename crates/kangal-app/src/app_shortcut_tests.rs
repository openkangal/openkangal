// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the keyboard shortcuts: the keys run the commands of the
//! session's table, a user binding replaces a default, keys typed into a text
//! field or a tool's value field are not shortcuts, and the editor window
//! records a combination.

use super::prefs::{MemoryPrefs, Prefs as _};
use super::tests::{harness, menu, press};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui::{self, Key, Modifiers};
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::shortcuts::{Shortcut, Shortcuts, SHORTCUTS_KEY};

fn sc(text: &str) -> Shortcut {
    Shortcut::parse(text).unwrap()
}

fn enter_sketcher(h: &mut Harness<'static, App>) {
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(60);
}

/// A document with something to undo: a sketch on the xy plane.
fn undoable(h: &mut Harness<'static, App>) {
    enter_sketcher(h);
    h.state_mut().session.run("exit_sketch");
    h.run_steps(3);
    assert!(h.state().session.cx.doc.can_undo());
    assert!(!h.state().session.cx.doc.can_redo());
}

fn with_prefs(prefs: &MemoryPrefs) -> Harness<'static, App> {
    let app = App::with_files(Box::new(MemoryFiles::default())).with_prefs(Box::new(prefs.clone()));
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut App| app.root(ui), app);
    h.run_steps(3);
    h
}

#[test]
fn the_default_shortcuts_still_work() {
    let mut h = harness();
    undoable(&mut h);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert!(h.state().session.cx.doc.can_redo(), "Ctrl+Z undoes");
    // Both of Redo's keys.
    h.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    h.run_steps(3);
    assert!(!h.state().session.cx.doc.can_redo(), "Ctrl+Y redoes");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert!(h.state().session.cx.doc.can_redo());
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run_steps(3);
    assert!(!h.state().session.cx.doc.can_redo(), "Ctrl+Shift+Z redoes");
    // F3 toggles the specification tree.
    assert!(h.state().session.cx.display.tree);
    h.key_press(Key::F3);
    h.run_steps(3);
    assert!(!h.state().session.cx.display.tree);
}

#[test]
fn a_reassigned_shortcut_works_and_the_old_key_does_not() {
    let mut h = harness();
    undoable(&mut h);
    h.state_mut()
        .session
        .set_shortcut("undo", sc("Ctrl+Q"), false, false);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert!(!h.state().session.cx.doc.can_redo(), "the old key is free");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Q);
    h.run_steps(3);
    assert!(h.state().session.cx.doc.can_redo(), "the new key undoes");
}

#[test]
fn the_menu_and_the_tooltip_show_the_effective_shortcut() {
    let mut h = harness();
    press(&mut h, "Edit");
    assert!(h.query_all_by_label_contains("Ctrl+Z").next().is_some());
    h.key_press(Key::Escape);
    h.run_steps(3);
    h.state_mut()
        .session
        .set_shortcut("undo", sc("Ctrl+Q"), false, false);
    h.run_steps(3);
    press(&mut h, "Edit");
    assert!(h.query_all_by_label_contains("Ctrl+Q").next().is_some());
    assert!(h.query_all_by_label_contains("Ctrl+Z").next().is_none());
}

#[test]
fn a_letter_is_a_shortcut_only_when_nothing_is_being_typed() {
    let mut h = harness();
    h.state_mut()
        .session
        .set_shortcut("view_specifications", sc("L"), false, false);
    // Typed into the tool search box: text, not a shortcut.
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(3);
    h.event(egui::Event::Key {
        key: Key::L,
        physical_key: Some(Key::L),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    h.event(egui::Event::Text("l".into()));
    h.run_steps(3);
    assert!(
        h.state().session.cx.display.tree,
        "no shortcut in a text box"
    );
    assert_eq!(h.state().search.query, "l");
    // Outside it, the letter runs the command.
    h.key_press(Key::Escape);
    h.run_steps(3);
    h.key_press(Key::L);
    h.run_steps(3);
    assert!(!h.state().session.cx.display.tree);
}

#[test]
fn digits_typed_into_a_tools_value_field_win_over_a_shortcut() {
    let mut h = harness();
    enter_sketcher(&mut h);
    h.state_mut()
        .session
        .set_shortcut("view_specifications", sc("5"), false, false);
    h.state_mut().session.run("line");
    h.run_steps(3);
    assert!(!h.state().session.live_fields().is_empty());
    h.key_press(Key::Num5);
    h.run_steps(3);
    assert!(h.state().session.cx.display.tree, "the digit is typing");
    // Without a running tool the same key is the shortcut.
    h.state_mut().session.cancel();
    h.run_steps(3);
    h.key_press(Key::Num5);
    h.run_steps(3);
    assert!(!h.state().session.cx.display.tree);
}

#[test]
fn a_shortcut_does_not_fire_while_typing_in_a_dialog_text_field() {
    let mut h = harness();
    h.state_mut().session.run("properties");
    h.run_steps(3);
    let before = h.state().session.cx.doc.can_undo();
    h.state_mut()
        .session
        .set_shortcut("view_specifications", sc("Ctrl+L"), false, false);
    // A text field of the dialog (its first: Properties has several) has
    // the keyboard.
    h.get_all_by_role(egui::accesskit::Role::TextInput)
        .next()
        .expect("a text field")
        .click();
    h.run_steps(3);
    h.key_press_modifiers(Modifiers::COMMAND, Key::L);
    h.run_steps(3);
    assert!(h.state().session.cx.display.tree);
    assert_eq!(h.state().session.cx.doc.can_undo(), before);
}

#[test]
fn the_editor_records_a_key_and_ok_stores_it() {
    let prefs = MemoryPrefs::default();
    let mut h = with_prefs(&prefs);
    menu(&mut h, "Tools", "Keyboard Shortcuts...");
    assert!(h.state().session.shortcut_editor().is_some());
    h.get_by_label("Keyboard Shortcuts");
    // Pick Redo from the list, narrowed by the search box.
    h.get_by_label("Search commands").type_text("redo");
    h.run_steps(3);
    h.state_mut()
        .session
        .shortcut_editor_mut()
        .unwrap()
        .select("redo");
    h.run_steps(3);
    press(&mut h, "Assign");
    assert!(h.state().session.shortcut_capturing());
    // A key the program keeps is refused with the reason.
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(h
        .query_all_by_label_contains("Enter is OK in a dialog")
        .next()
        .is_some());
    press(&mut h, "Assign");
    // While recording, a combination is not run as a command (Ctrl+Z is Undo).
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    // Ctrl+Z belongs to Undo: the window asks.
    assert!(h
        .query_all_by_label_contains("Ctrl+Z is already the shortcut of Undo")
        .next()
        .is_some());
    press(&mut h, "Keep");
    assert!(h.state().session.shortcut_bindings().of("redo").len() == 2);
    // A free one is recorded in the draft, applied and stored on OK.
    press(&mut h, "Assign");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Q);
    h.run_steps(3);
    assert_eq!(
        h.state().session.shortcut_command(&sc("Ctrl+Q")),
        None,
        "not applied before OK"
    );
    assert!(prefs.get(SHORTCUTS_KEY).is_none());
    press(&mut h, "OK");
    assert!(h.state().session.shortcut_editor().is_none());
    assert_eq!(
        h.state().session.shortcut_command(&sc("Ctrl+Q")),
        Some("redo")
    );
    let stored = prefs.get(SHORTCUTS_KEY).expect("OK stores the shortcuts");
    assert!(Shortcuts::from_json(&stored)
        .of("redo")
        .contains(&sc("Ctrl+Q")));
    // A restart finds them.
    let h2 = with_prefs(&prefs);
    assert_eq!(
        h2.state().session.shortcut_command(&sc("Ctrl+Q")),
        Some("redo")
    );
}

#[test]
fn cancel_and_esc_drop_the_draft() {
    let mut h = harness();
    menu(&mut h, "Tools", "Keyboard Shortcuts...");
    h.state_mut()
        .session
        .shortcut_editor_mut()
        .unwrap()
        .select("line");
    h.state_mut()
        .session
        .shortcut_editor_mut()
        .unwrap()
        .start_capture();
    // Esc stops the recording but keeps the window.
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(h.state().session.shortcut_editor().is_some());
    assert!(!h.state().session.shortcut_capturing());
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(h.state().session.shortcut_editor().is_none());
    assert!(h.state_mut().session.take_shortcuts_change().is_none());
}

#[test]
fn two_keys_run_a_command_and_the_status_line_tells_the_second() {
    let mut h = harness();
    let session = &mut h.state_mut().session;
    session.set_shortcut("view_specifications", sc("S R"), false, false);
    let tree = |h: &Harness<'static, App>| h.state().session.cx.display.tree;
    let told = |h: &Harness<'static, App>| h.query_by_label_contains("S, then: R").is_some();
    h.key_press(Key::S);
    h.run_steps(3);
    assert!(tree(&h) && told(&h));
    h.key_press(Key::R);
    h.run_steps(3);
    assert!(!tree(&h) && !told(&h));
    // A key that starts nothing acts at once, also in the wait.
    h.key_press(Key::S);
    h.run_steps(2);
    h.key_press(Key::F3);
    h.run_steps(2);
    assert!(!told(&h) && tree(&h) == false);
    // The wait ends by itself.
    h.key_press(Key::S);
    h.run_steps(120);
    assert!(!told(&h));
    h.key_press(Key::R);
    h.run_steps(3);
    assert!(!tree(&h));
}

/// Esc ends the wait and leaves the running command.
#[test]
fn esc_ends_only_the_wait_for_the_second_key() {
    let mut h = harness();
    enter_sketcher(&mut h);
    let session = &mut h.state_mut().session;
    session.set_shortcut("view_specifications", sc("S R"), false, false);
    session.run("line");
    h.run_steps(3);
    h.key_press(Key::S);
    h.run_steps(3);
    h.key_press(Key::Escape);
    h.run_steps(3);
    let session = &h.state().session;
    assert_eq!(session.active_id(), Some("line"));
    assert_eq!(session.shortcut_wait_text(), None);
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_ne!(h.state().session.active_id(), Some("line"));
}

/// A right click on a command, one in a menu and one that is greyed out too,
/// leads to the editor that waits for its keys.
#[test]
fn a_right_click_on_a_command_assigns_and_removes_its_shortcut() {
    let mut h = harness();
    press(&mut h, "Edit");
    assert!(!h.state().session.enabled("undo"));
    h.get_by_label_contains("Ctrl+Z").click_secondary();
    h.run_steps(3);
    press(&mut h, "Assign Shortcut...");
    let editor = h.state().session.shortcut_editor().expect("the editor");
    assert_eq!((editor.selected, editor.capturing), (Some("undo"), true));
    // One key is taken at once; two when they are asked for.
    h.key_press_modifiers(Modifiers::COMMAND, Key::Q);
    h.run_steps(3);
    assert!(!h.state().session.shortcut_capturing());
    press(&mut h, "Assign Two Keys");
    h.key_press(Key::S);
    h.run_steps(2);
    h.key_press(Key::U);
    h.run_steps(3);
    press(&mut h, "OK");
    let label = |h: &Harness<'static, App>| h.state().session.shortcut_label("undo");
    assert_eq!(label(&h).as_deref(), Some("Ctrl+Z, Ctrl+Q, S U"));
    press(&mut h, "Edit");
    h.get_by_label_contains("S U").click_secondary();
    h.run_steps(3);
    press(&mut h, "Remove Shortcut");
    assert_eq!(label(&h), None);
}

#[test]
fn a_file_brings_the_shortcuts_after_a_look_at_what_changes() {
    let files = MemoryFiles::default();
    let mut own = Shortcuts::default();
    own.assign("line", sc("S L"), false, false);
    *files.macro_text.borrow_mut() = Some(own.to_json());
    let app = App::with_files(Box::new(files.clone()));
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut App| app.root(ui), app);
    h.run_steps(3);
    menu(&mut h, "Tools", "Keyboard Shortcuts...");
    press(&mut h, "Load from File...");
    assert!(h.query_by_label_contains("S L").is_some());
    press(&mut h, "Use These");
    press(&mut h, "Save to File...");
    let (name, bytes) = files.exported.borrow().clone().expect("a file");
    assert_eq!(name, "keyboard-shortcuts.json");
    assert_eq!(String::from_utf8(bytes).unwrap(), own.to_json());
    press(&mut h, "OK");
    assert_eq!(
        h.state().session.shortcut_label("line").as_deref(),
        Some("S L")
    );
}

#[test]
fn customize_has_a_page_for_the_keyboard() {
    let mut h = harness();
    h.state_mut().session.run("customize");
    h.run_steps(3);
    press(&mut h, "Keyboard");
    // The list is longer than the window.
    h.get_by_label("Select All").scroll_to_me();
    h.run_steps(3);
    press(&mut h, "Select All");
    let editor = h.state().session.shortcut_editor().expect("the editor");
    assert_eq!(editor.selected, Some("select_all"));
}
