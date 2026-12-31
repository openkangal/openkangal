// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI test of Tools > Options: the window opens from the Tools menu, a change
//! applies on OK, is stored in the preferences and is found again by the next
//! start; Cancel changes nothing.

#![allow(clippy::field_reassign_with_default)]

use super::prefs::{MemoryPrefs, Prefs as _};
use super::tests::{menu, press};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::options::{Options, OPTIONS_KEY};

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
fn tools_options_changes_a_value_and_ok_applies_and_stores_it() {
    let prefs = MemoryPrefs::default();
    let mut h = with_prefs(&prefs);
    menu(&mut h, "Tools", "Options...");
    assert_eq!(h.state().session.active_id(), Some("options"));
    for text in [
        "Options",
        "General",
        "Display",
        "Sketcher",
        "Navigation",
        "Language",
        "Reset to defaults",
        "Search",
    ] {
        h.get_by_label(text);
    }
    // Nothing is applied or stored before OK.
    h.get_by_label("Navigation").click();
    h.run_steps(3);
    h.get_by_label("Invert zoom direction").click();
    h.run_steps(3);
    assert!(!h.state().session.options().zoom_invert);
    assert!(prefs.get(OPTIONS_KEY).is_none());
    press(&mut h, "OK");
    assert_eq!(h.state().session.active_id(), None);
    assert!(h.state().session.options().zoom_invert);
    let stored = prefs.get(OPTIONS_KEY).expect("OK stores the options");
    assert!(Options::from_json(&stored).zoom_invert);

    // A restart finds them.
    let h2 = with_prefs(&prefs);
    assert!(h2.state().session.options().zoom_invert);
}

#[test]
fn cancel_leaves_the_options_and_the_preferences_alone() {
    let prefs = MemoryPrefs::default();
    let mut h = with_prefs(&prefs);
    menu(&mut h, "Tools", "Options...");
    h.get_by_label("Sketcher").click();
    h.run_steps(3);
    h.get_by_label("Show constraint symbols").click();
    h.run_steps(3);
    press(&mut h, "Cancel");
    assert_eq!(*h.state().session.options(), Options::default());
    assert!(prefs.get(OPTIONS_KEY).is_none());
}

#[test]
fn a_search_shows_rows_of_other_pages_and_a_changed_row_resets() {
    let mut h = with_prefs(&MemoryPrefs::default());
    menu(&mut h, "Tools", "Options...");
    let s = &mut h.state_mut().session;
    s.set_field_text("o_search", "undo");
    h.run_steps(3);
    h.get_by_label("Undo steps kept");
    assert!(h.query_by_label("Language").is_none());
    h.state_mut()
        .session
        .set_field_text("o_search", "invert zoom");
    h.run_steps(3);
    assert!(h.query_by_label("Reset").is_none(), "nothing is changed");
    h.get_by_label("Invert zoom direction").click();
    h.run_steps(3);
    h.get_by_label("Reset").click();
    h.run_steps(3);
    assert!(h.query_by_label("Reset").is_none());
    press(&mut h, "OK");
    assert_eq!(*h.state().session.options(), Options::default());
}

#[test]
fn stored_options_are_applied_at_start() {
    let prefs = MemoryPrefs::default();
    let mut o = Options::default();
    o.language = kangal_core::i18n::Lang::Tr;
    o.grid_primary = 20.0;
    let mut store = prefs.clone();
    store.set(OPTIONS_KEY, o.to_json());
    let h = with_prefs(&prefs);
    assert_eq!(h.state().session.lang, kangal_core::i18n::Lang::Tr);
    assert_eq!(h.state().session.cx.grid.primary, 20.0);
    h.get_by_label("Araçlar");
}

/// Back from a later version of the program: what that one had stored stays
/// beside what this one writes.
#[test]
fn the_options_of_a_later_version_are_kept_aside() {
    let mut prefs = MemoryPrefs::default();
    let later = r#"{"version": 99, "language": "en", "future_setting": 1}"#;
    prefs.set(OPTIONS_KEY, later.into());
    let mut h = with_prefs(&prefs);
    menu(&mut h, "Tools", "Options...");
    h.get_by_label("Navigation").click();
    h.run_steps(3);
    h.get_by_label("Invert zoom direction").click();
    h.run_steps(3);
    press(&mut h, "OK");
    assert!(Options::from_json(&prefs.get(OPTIONS_KEY).unwrap()).zoom_invert);
    assert_eq!(prefs.get("options.version99").as_deref(), Some(later));
}
