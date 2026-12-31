// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window around a command dialog: Escape over an open list, the
//! footer when the rows grow, and a click whose button moves away.

use super::tests::{harness, harness_sized, press, rectangle_sketch};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui::{self, Key};
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;

type H = Harness<'static, App>;

/// The Pad dialog on a rectangle.
fn pad_dialog(h: &mut H) {
    rectangle_sketch(h);
    press(h, "Finish Sketch");
    h.run_steps(30);
    press(h, "Pad");
    h.get_by_label("Pad Definition");
}

fn combo(h: &H) -> egui::Pos2 {
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .expect("a list")
        .rect()
        .center()
}

#[test]
fn escape_closes_an_open_list_and_leaves_the_dialog() {
    let mut h = harness();
    pad_dialog(&mut h);
    let pos = combo(&h);
    super::tests::click_at(&mut h, pos);
    assert!(egui::Popup::is_any_open(&h.ctx), "the list is open");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!egui::Popup::is_any_open(&h.ctx), "the list is closed");
    assert_eq!(h.state().session.active_id(), Some("pad"));
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), None);
}

#[test]
fn escape_closes_an_open_menu_and_leaves_the_dialog() {
    let mut h = harness();
    pad_dialog(&mut h);
    press(&mut h, "File");
    assert!(egui::Popup::is_any_open(&h.ctx), "the menu is open");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    assert_eq!(h.state().session.active_id(), Some("pad"));
}

#[test]
fn the_buttons_stay_in_sight_when_the_dialog_grows() {
    for height in [420.0, 620.0, 1025.0] {
        let size = egui::vec2(1400.0, height);
        let mut h = harness_sized(MemoryFiles::default(), size);
        pad_dialog(&mut h);
        let visible = |h: &H| {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let window = h.state().dialog_rect;
            for label in ["OK", "Cancel"] {
                let button = h.get_by_label(label).rect();
                assert!(
                    screen.contains_rect(button) && window.contains_rect(button),
                    "{height}: {label} {button:?} in {window:?}"
                );
            }
        };
        visible(&h);
        // A long message below the rows: as soon as the window drew again.
        h.state_mut().session.error = Some("err_ana_no_result");
        h.run_steps(2);
        visible(&h);
        h.state_mut().session.error = None;
        // The dialog with the most rows.
        h.state_mut().session.cancel();
        h.state_mut().session.run("options");
        h.run_steps(3);
        visible(&h);
    }
}

#[test]
fn a_click_is_meant_for_the_button_that_was_pressed() {
    let mut h = harness();
    pad_dialog(&mut h);
    let ok = h.get_by_label("OK").rect().center();
    let button = |pressed| egui::Event::PointerButton {
        pos: ok,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(ok));
    h.run_steps(2);
    h.event(button(true));
    h.run_steps(1);
    // What the press committed adds a line above the buttons.
    h.state_mut().session.error = Some("err_ana_no_result");
    h.run_steps(2);
    assert!(!h.get_by_label("OK").rect().contains(ok), "it moved");
    h.event(button(false));
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), None, "OK was taken");
}
