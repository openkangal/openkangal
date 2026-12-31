// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `session_shortcuts` with the built-in modules installed.

use crate::command::FileRequest;
use crate::session::Session;
use crate::session_shortcut_keys::KeyPress;
use crate::shortcuts::{Assign, Clash, Shortcut, Shortcuts, SECOND_KEY_WAIT};
use crate::workbench::{commands, tool_options};

fn sc(text: &str) -> Shortcut {
    Shortcut::parse(text).unwrap()
}

/// Every combination `app.rs` handled before the table existed, with the
/// command it ran.
const FORMER: &[(&str, &str)] = &[
    ("Ctrl+N", "new"),
    ("Ctrl+O", "open"),
    ("Ctrl+S", "save"),
    ("F3", "view_specifications"),
    ("Del", "delete"),
    ("Ctrl+Z", "undo"),
    ("Ctrl+Y", "redo"),
    ("Ctrl+Shift+Z", "redo"),
    // Edit > Properties.
    ("Alt+Enter", "object_properties"),
    // Cut, Copy, Paste of features.
    ("Ctrl+X", "cut"),
    ("Ctrl+C", "copy"),
    ("Ctrl+V", "paste"),
    // Several documents: Close and the Window menu's cycling.
    ("Ctrl+W", "close"),
    ("Ctrl+Tab", "window_next"),
    ("Ctrl+Shift+Tab", "window_previous"),
    // Manual update.
    ("Ctrl+U", "update"),
    // Selection and view commands of 2026-12.
    ("Ctrl+A", "select_all"),
    ("Ctrl+F", "search"),
    ("Ctrl+Shift+F", "tree_filter"),
    ("Shift+Left", "view_turn_left"),
    ("Shift+Right", "view_turn_right"),
    ("Shift+Up", "view_turn_up"),
    ("Shift+Down", "view_turn_down"),
    ("F11", "view_full_screen"),
    // Printing a drawing.
    ("Ctrl+P", "drawing_print"),
];

#[test]
fn the_about_window_opens_without_a_document_and_closes() {
    let mut ws = crate::workspace::Workspace::new();
    assert!(ws.run("close"));
    assert!(!ws.has_document());
    assert!(ws.enabled("about"));
    assert!(!ws.about_open());
    assert!(ws.run("about"));
    assert!(ws.about_open());
    ws.close_about();
    assert!(!ws.about_open());
    assert!(crate::workbench::help_menu_commands().contains(&"about"));
}

#[test]
fn report_a_problem_without_the_site_asks_for_the_issue_page_once() {
    let mut ws = crate::workspace::Workspace::new();
    ws.set_site_live(false);
    assert!(ws.run("close"));
    assert!(ws.enabled("report_problem"));
    assert_eq!(ws.take_open_url(), None);
    assert!(ws.run("report_problem"));
    let url = ws.take_open_url().expect("the page to open");
    assert!(url.starts_with(crate::version::ISSUES_NEW_URL));
    assert!(url.contains(&crate::version::url_encode(&crate::version::display_name())));
    assert_eq!(ws.take_open_url(), None);
    assert!(crate::workbench::help_menu_commands().contains(&"report_problem"));
}

#[test]
fn the_guide_opens_in_the_browser_without_a_document() {
    let mut ws = crate::workspace::Workspace::new();
    assert!(ws.run("close"));
    assert!(ws.enabled("open_guide"));
    assert!(ws.run("open_guide"));
    let url = ws.take_open_url();
    assert_eq!(url, Some(ws.site_page("guide")));
    ws.set_site_live(false);
    assert!(ws.run("open_guide"));
    let url = ws.take_open_url();
    assert_eq!(url.as_deref(), Some(crate::version::GUIDE_URL));
    assert!(crate::workbench::help_menu_commands().contains(&"open_guide"));
}

#[test]
fn the_defaults_are_what_the_window_always_did() {
    let s = Session::new();
    for (text, id) in FORMER {
        assert_eq!(s.shortcut_command(&sc(text)), Some(*id), "{text}");
    }
    // Nothing else has a default shortcut.
    let total: usize = s.shortcuts().iter().map(|(_, l)| l.len()).sum();
    assert_eq!(total, FORMER.len());
    assert_eq!(
        s.shortcut_label("redo").as_deref(),
        Some("Ctrl+Y, Ctrl+Shift+Z")
    );
    assert_eq!(s.shortcut_label("line"), None);
}

#[test]
fn a_new_binding_replaces_the_old_key() {
    let mut s = Session::new();
    assert!(s.take_shortcuts_change().is_none());
    assert_eq!(
        s.set_shortcut("undo", sc("Ctrl+Q"), false, false),
        Assign::Done
    );
    assert_eq!(s.shortcut_command(&sc("Ctrl+Q")), Some("undo"));
    assert_eq!(s.shortcut_command(&sc("Ctrl+Z")), None);
    assert_eq!(s.shortcut_label("undo").as_deref(), Some("Ctrl+Q"));
    let stored = s.take_shortcuts_change().expect("stored");
    assert!(s.take_shortcuts_change().is_none());
    // The front end hands it back at the next start.
    let mut next = Session::new();
    next.set_shortcuts(Shortcuts::from_json(&stored.to_json()));
    assert_eq!(next.shortcut_command(&sc("Ctrl+Q")), Some("undo"));
    assert!(next.take_shortcuts_change().is_none());
    next.reset_shortcut("undo");
    assert_eq!(next.shortcut_command(&sc("Ctrl+Z")), Some("undo"));
}

#[test]
fn a_refused_assignment_stores_nothing() {
    let mut s = Session::new();
    assert_eq!(
        s.set_shortcut("line", sc("Ctrl+Z"), true, false),
        Assign::Conflict(vec![Clash {
            command: "undo",
            shortcut: sc("Ctrl+Z")
        }])
    );
    assert!(matches!(
        s.set_shortcut("line", sc("Esc"), true, true),
        Assign::Reserved(_)
    ));
    assert!(s.take_shortcuts_change().is_none());
    assert_eq!(
        s.set_shortcut("line", sc("Ctrl+Z"), true, true),
        Assign::Done
    );
    assert_eq!(s.shortcut_command(&sc("Ctrl+Z")), Some("line"));
    s.clear_shortcut("redo");
    assert_eq!(s.shortcut_command(&sc("Ctrl+Y")), None);
    s.reset_all_shortcuts();
    assert_eq!(s.shortcut_command(&sc("Ctrl+Z")), Some("undo"));
    assert_eq!(s.shortcut_command(&sc("Ctrl+Y")), Some("redo"));
}

#[test]
fn the_editor_command_opens_a_draft_that_ok_applies_and_cancel_drops() {
    let mut s = Session::new();
    assert!(s.run("shortcuts"));
    assert!(s.shortcut_editor().is_some());
    let rows = s.shortcut_rows("redo");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].shortcuts, ["Ctrl+Y", "Ctrl+Shift+Z"]);
    let e = s.shortcut_editor_mut().unwrap();
    e.select("line");
    e.start_capture();
    assert!(s.shortcut_capturing());
    let e = s.shortcut_editor_mut().unwrap();
    assert_eq!(e.press(sc("L")), Assign::Done);
    // Not applied yet.
    assert_eq!(s.shortcut_command(&sc("L")), None);
    s.shortcut_editor_cancel();
    assert!(s.shortcut_editor().is_none());
    assert!(s.take_shortcuts_change().is_none());
    s.run("shortcuts");
    let e = s.shortcut_editor_mut().unwrap();
    e.select("line");
    e.start_capture();
    e.press(sc("L"));
    s.shortcut_editor_ok();
    assert_eq!(s.shortcut_command(&sc("L")), Some("line"));
    assert!(s.take_shortcuts_change().is_some());
    // OK without a change stores nothing.
    s.run("shortcuts");
    s.shortcut_editor_ok();
    assert!(s.take_shortcuts_change().is_none());
}

#[test]
fn the_list_is_searchable_and_covers_every_command() {
    let mut s = Session::new();
    s.run("shortcuts");
    let all = s.shortcut_rows("");
    let expected = commands()
        .iter()
        .filter(|c| !tool_options().contains(&c.id))
        .count();
    assert_eq!(all.len(), expected);
    assert!(all.iter().any(|r| r.id == "shortcuts"));
    // Words match the name and the location.
    assert!(s.shortcut_rows("undo").iter().any(|r| r.id == "undo"));
    assert!(s
        .shortcut_rows("sketcher line")
        .iter()
        .any(|r| r.id == "line"));
    assert!(s.shortcut_rows("zzzz").is_empty());
    // Without the editor there is no list.
    s.shortcut_editor_cancel();
    assert!(s.shortcut_rows("").is_empty());
}

#[test]
fn the_editor_command_is_in_the_tools_menu() {
    assert!(crate::workbench::tools_menu_commands().contains(&"shortcuts"));
}

#[test]
fn a_first_key_waits_a_moment_and_tells_the_second_ones() {
    let mut s = Session::new();
    s.set_shortcut("line", sc("S L"), false, false);
    s.set_shortcut("circle", sc("S C"), false, false);
    s.set_shortcut("redo", sc("S Y"), true, false);
    let key = |text: &str| sc(text).first;
    assert_eq!(s.press_key(key("S"), 1.0, &[]), KeyPress::Waits);
    let text = s.shortcut_wait_text().unwrap();
    assert!(text.starts_with("S, then: "), "{text}");
    assert!(text.contains("L Line") && text.contains("Y Redo"), "{text}");
    assert_eq!(s.press_key(key("L"), 1.4, &[]), KeyPress::Runs("line"));
    assert_eq!(s.shortcut_wait_text(), None);
    // Too late: the second key is a first one again.
    s.press_key(key("S"), 5.0, &[]);
    assert_eq!(s.shortcut_wait_until(5.0 + SECOND_KEY_WAIT), None);
    assert_eq!(s.press_key(key("L"), 7.0, &[]), KeyPress::Nothing);
    // A key that is no second one does what it always does, at once.
    s.press_key(key("S"), 10.0, &[]);
    assert_eq!(
        s.press_key(key("Ctrl+Z"), 10.1, &[]),
        KeyPress::Runs("undo")
    );
    assert_eq!(s.shortcut_wait_text(), None);
    // No key waits that starts nothing.
    assert_eq!(s.press_key(key("Q"), 11.0, &[]), KeyPress::Nothing);
    assert_eq!(s.shortcut_wait_text(), None);
    // Esc.
    s.press_key(key("S"), 20.0, &[]);
    assert_eq!(s.press_key(key("Esc"), 20.1, &[]), KeyPress::Nothing);
    assert_eq!(s.shortcut_wait_text(), None);
    // Where only some commands count.
    assert_eq!(s.press_key(key("S"), 30.0, &["undo"]), KeyPress::Nothing);
    assert_eq!(s.press_key(key("S"), 30.0, &["redo"]), KeyPress::Waits);
    assert_eq!(s.press_key(key("L"), 30.1, &["redo"]), KeyPress::Nothing);
}

#[test]
fn a_command_gets_and_loses_its_shortcut_from_its_own_menu() {
    let mut s = Session::new();
    s.assign_shortcut("line");
    assert!(s.shortcut_capturing());
    let e = s.shortcut_editor_mut().unwrap();
    assert_eq!(e.selected, Some("line"));
    e.record(sc("L").first);
    s.shortcut_editor_ok();
    assert_eq!(s.shortcut_command(&sc("L")), Some("line"));
    s.remove_shortcut("line");
    assert_eq!(s.shortcut_label("line"), None);
    s.assign_shortcut("line");
    let e = s.shortcut_editor_mut().unwrap();
    e.record(sc("Ctrl+Z").first);
    assert!(s.shortcut_question().unwrap().contains("Undo"));
    // No command, or an option of a tool: nothing opens.
    s.shortcut_editor_cancel();
    s.assign_shortcut("nonsense");
    s.assign_shortcut(tool_options()[0]);
    assert!(s.shortcut_editor().is_none());
}

#[test]
fn a_file_is_shown_before_it_is_taken() {
    let mut s = Session::new();
    s.assign_shortcut("line");
    s.shortcut_editor_mut().unwrap().press(sc("S L"));
    s.save_shortcuts_file();
    let Some(FileRequest::Export {
        bytes, extension, ..
    }) = s.cx.file_request.take()
    else {
        panic!("a file to store");
    };
    assert_eq!(extension, "json");
    let text = String::from_utf8(bytes).unwrap();
    let mut other = Session::new();
    other.run("shortcuts");
    other.load_shortcuts_file();
    let Some(FileRequest::Text { field, .. }) = other.cx.file_request.take() else {
        panic!("a file to read");
    };
    other.text_file(field, "C:\\keys\\mine.json", &text);
    let loading = other.shortcut_editor().unwrap().loading.clone().unwrap();
    assert_eq!(
        (loading.name.as_str(), loading.changes.len()),
        ("mine.json", 1)
    );
    other.shortcut_editor_mut().unwrap().answer_loading(false);
    other.shortcut_editor_ok();
    assert_eq!(other.shortcut_label("line"), None);
    other.text_file(field, "", &text);
    other.shortcut_editor_mut().unwrap().answer_loading(true);
    other.shortcut_editor_ok();
    assert_eq!(other.shortcut_label("line").as_deref(), Some("S L"));
    other.text_file(field, "", "not one");
    let e = other.shortcut_editor().unwrap();
    assert_eq!(
        (e.loading.is_none(), e.file_note),
        (true, Some("sc_file_bad"))
    );
}
