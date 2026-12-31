// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the tool search box in the status bar.

use super::tests::harness;
use super::App;
use eframe::egui::{self, Key, Modifiers};
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;

fn focus_search(h: &mut Harness<'static, App>) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(3);
}

fn type_text(h: &mut Harness<'static, App>, text: &str) {
    h.event(egui::Event::Text(text.to_owned()));
    h.run_steps(3);
}

fn enter_sketcher(h: &mut Harness<'static, App>) {
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(60);
}

#[test]
fn ctrl_k_focuses_the_box_and_enter_starts_the_tool() {
    let mut h = harness();
    enter_sketcher(&mut h);
    focus_search(&mut h);
    type_text(&mut h, "circ");
    assert_eq!(h.state().search.query, "circ");
    // The list is open: the first row is Circle, with its place.
    assert!(h
        .query_all_by_label_contains("Circles, Sketcher \u{203A} CREATE")
        .next()
        .is_some());
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("circle"));
    assert_eq!(h.state().search.query, "", "the box is cleared");
}

#[test]
fn keys_typed_in_the_box_do_not_reach_the_program() {
    let mut h = harness();
    enter_sketcher(&mut h);
    h.state_mut().session.run("line");
    focus_search(&mut h);
    // Del, a digit and the mode key belong to the box while it has the focus.
    type_text(&mut h, "4m");
    h.key_press(Key::Delete);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("line"));
    assert_eq!(h.state().search.query, "4m");
    // Esc closes the box only; the running tool stays.
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().search.query, "");
    assert_eq!(h.state().session.active_id(), Some("line"));
}

#[test]
fn a_tool_that_cannot_run_does_not_start() {
    let mut h = harness();
    focus_search(&mut h);
    // Only the Sketcher's Elongated Hole matches ("circle" and "spline"
    // would find the wireframe Circle or Spline first, which can start).
    type_text(&mut h, "elongated");
    assert!(h
        .query_all_by_label_contains("Needs the Sketcher workbench")
        .next()
        .is_some());
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), None);
    assert_eq!(h.state().search.query, "elongated", "the list stays open");
}

#[test]
fn a_click_on_a_row_starts_the_tool() {
    let mut h = harness();
    enter_sketcher(&mut h);
    focus_search(&mut h);
    type_text(&mut h, "rect");
    h.get_by_label("Rectangles, Sketcher \u{203A} CREATE")
        .click();
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("rectangle"));
    assert_eq!(h.state().search.query, "");
}

#[test]
fn arrow_keys_move_and_f2_opens_the_library_entry() {
    let mut h = harness();
    focus_search(&mut h);
    type_text(&mut h, "pad");
    h.key_press(Key::F2);
    h.run_steps(3);
    assert!(h.state().library.open);
    assert_eq!(h.state().library.selected, Some("pad"));
    // Down moves the highlight; Up moves it back.
    focus_search(&mut h);
    type_text(&mut h, "o");
    assert_eq!(h.state().search.selected(), 0);
    h.key_press(Key::ArrowDown);
    h.run_steps(2);
    assert_eq!(h.state().search.selected(), 1);
    h.key_press(Key::ArrowUp);
    h.run_steps(2);
    assert_eq!(h.state().search.selected(), 0);
}

#[test]
fn a_command_line_runs_by_id_or_name() {
    let mut h = harness();
    focus_search(&mut h);
    type_text(&mut h, "c:Pad");
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("pad"));
    assert_eq!(h.state().search.query, "", "the box is cleared");
}

#[test]
fn an_unknown_or_unavailable_command_line_keeps_its_text_and_says_why() {
    let mut h = harness();
    focus_search(&mut h);
    type_text(&mut h, "c:nonsense");
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().search.query, "c:nonsense");
    assert_eq!(h.state().session.active_id(), None);
    h.get_by_label("Unknown command: nonsense");
    // A command of another workbench: the same reason as a disabled row.
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    type_text(&mut h, "c:circle");
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().search.query, "c:circle");
    h.get_by_label("Needs the Sketcher workbench");
    // Typing clears the note.
    type_text(&mut h, "x");
    assert!(h.query_by_label("Needs the Sketcher workbench").is_none());
}

/// A Part Design tool that is only in its group's menu, and its name. Every
/// CREATE command is a button by default: Rib is moved to the menu.
pub(super) fn unpinned_tool(h: &mut Harness<'static, App>) -> (&'static str, String) {
    let s = &mut h.state_mut().session;
    let id = "rib";
    let place = kangal_core::tool_search::place_of(s, id).unwrap();
    assert!(place.pinned, "a small button by default");
    assert!(s.set_ribbon_pin(&place.group, id, false));
    h.run_steps(3);
    let s = &h.state().session;
    (id, kangal_core::i18n::tr(s.lang, id).to_owned())
}

/// Show in the ribbon: the pin of a row pins the tool as a large button of its
/// group; the list stays open.
#[test]
fn the_pin_of_a_search_row_shows_the_tool_in_the_ribbon() {
    let mut h = harness();
    h.run_steps(3);
    let (id, name) = unpinned_tool(&mut h);
    assert!(h.query_by_label(&name).is_none(), "no button yet");
    focus_search(&mut h);
    type_text(&mut h, &name);
    let pin = super::ribbon_menu::pin_label(kangal_core::i18n::Lang::En, id);
    h.get_by_label(&pin).click();
    h.run_steps(3);
    let place = kangal_core::tool_search::place_of(&h.state().session, id).unwrap();
    assert!(place.pinned, "pinned from the search");
    assert!(h.query_by_label(&pin).is_some(), "the list stays open");
    // Unpinned again from the same toggle.
    h.get_by_label(&pin).click();
    h.run_steps(3);
    assert!(
        !kangal_core::tool_search::place_of(&h.state().session, id)
            .unwrap()
            .pinned
    );
    // Choosing it while it is only in its group's menu: its toolbar is
    // highlighted and the status line says where it is.
    h.get_by_label_contains(&format!("{name}, ")).click();
    h.run_steps(3);
    assert!(
        h.state().search.flash.is_some(),
        "the toolbar is highlighted"
    );
    let note = h.state().session.status_text.clone().expect("where it is");
    assert!(note.contains(&name), "{note}");
}
