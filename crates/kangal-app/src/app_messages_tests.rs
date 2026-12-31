// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bell, the panel of messages and what floats over the view
//! (docs/design/messages.md).

use super::tests::*;
use super::App;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;

const BROKEN: &str = "This is not a valid OpenKangal part file.";

fn is_shown(h: &Harness<'static, App>, label: &str) -> bool {
    h.query_all_by_label_contains(label).next().is_some()
}

/// The window after a file that cannot be read.
fn with_an_error() -> Harness<'static, App> {
    let mut h = harness();
    h.state_mut().session.set_site_live(false);
    h.state_mut().session.opened("garbage", None);
    h.run_steps(3);
    h
}

#[test]
fn an_error_goes_from_the_view_by_itself_and_stays_in_the_panel() {
    let mut h = with_an_error();
    assert!(is_shown(&h, BROKEN));
    h.state_mut().set_floats_left(0.01);
    h.run_steps(5);
    assert!(!is_shown(&h, BROKEN));
    let session = &h.state().session;
    assert!(session.notice.is_none());
    assert_eq!(session.messages().unread(), 1);
    press(&mut h, "Messages");
    assert!(is_shown(&h, BROKEN));
    assert_eq!(h.state().session.messages().unread(), 0);
    press(&mut h, "Warnings");
    assert!(!is_shown(&h, BROKEN));
    press(&mut h, "Errors");
    assert!(is_shown(&h, BROKEN));
    press(&mut h, "Remove");
    assert!(!is_shown(&h, BROKEN) && is_shown(&h, "There is nothing new."));
}

#[test]
fn details_open_the_panel() {
    let mut h = with_an_error();
    press(&mut h, "Details");
    h.run_steps(3);
    assert!(!is_shown(&h, "Dismiss") && is_shown(&h, "Clear All"));
    press(&mut h, "Clear All");
    assert!(!is_shown(&h, BROKEN));
}

#[test]
fn the_pointer_holds_a_message() {
    let mut h = with_an_error();
    let at = h.get_by_label(BROKEN).rect().center();
    h.hover_at(at);
    h.run_steps(2);
    h.state_mut().set_floats_left(0.01);
    h.run_steps(20);
    assert!(is_shown(&h, BROKEN));
    h.hover_at(eframe::egui::Pos2::ZERO);
    h.run_steps(5);
    assert!(!is_shown(&h, BROKEN));
}

/// Settings whose file was damaged.
struct Damaged;

impl super::prefs::Prefs for Damaged {
    fn get(&self, _key: &str) -> Option<String> {
        None
    }
    fn set(&mut self, _key: &str, _value: String) {}
    fn set_damaged_aside(&mut self) -> Option<String> {
        Some("C:/settings/preferences.damaged.json".into())
    }
}

#[test]
fn settings_that_were_damaged_are_told_with_their_place() {
    let files = crate::files::MemoryFiles::default();
    let app = App::with_files(Box::new(files)).with_prefs(Box::new(Damaged));
    let told: Vec<_> = app.session.messages().iter().collect();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].kind, kangal_core::messages::Kind::Warning);
    assert!(!told[0].read);
    let text = &told[0].text;
    assert!(text.contains("preferences.damaged.json"), "{text}");
}
