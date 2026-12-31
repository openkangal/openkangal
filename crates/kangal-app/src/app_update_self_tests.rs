// SPDX-License-Identifier: AGPL-3.0-or-later
//! The button that takes a newer version, in the list of notices
//! (docs/design/site.md, "The update"). What it does beside the window is tested in
//! `kangal-update`; nothing here is fetched or exchanged.

use super::site_tests::{live, shown};
use super::tests::*;
use super::App;
use egui_kittest::Harness;
use kangal_update::work::State;
use kangal_update::{list, Why};

const KEY: [u8; 32] = [7; 32];

/// The list of notices with a newer version, and an update that stands at `state`.
fn at(state: Option<State>) -> Harness<'static, App> {
    let mut h = live();
    let app = h.state_mut();
    app.session.told_of_notices();
    app.session.check_for_newer(1_802_217_600);
    app.set_update(KEY, state);
    h.run_steps(5);
    h.state_mut().session.open_notices();
    h.run_steps(3);
    h
}

#[test]
fn without_a_key_the_button_leads_to_the_page() {
    let mut h = live();
    h.state_mut().session.told_of_notices();
    h.state_mut().session.check_for_newer(1_802_217_600);
    h.run_steps(5);
    h.state_mut().session.open_notices();
    h.run_steps(3);
    // Also with a key: the program of the tests has another name than ours.
    assert!(shown(&h, "Download") && !shown(&h, "Update Now"));
}

#[test]
fn with_a_key_it_is_taken_by_a_button() {
    let h = at(None);
    let possible = list::system().is_some();
    assert_eq!(shown(&h, "Update Now"), possible);
    assert_eq!(shown(&h, "Download"), !possible);
}

#[test]
fn the_progress_is_told_and_can_be_stopped() {
    let mut h = at(Some(State::Fetching(12_300_000, 80_000_000)));
    assert!(shown(&h, "12.3 of 80.0 MB"));
    press(&mut h, "Stop the Update");
    assert!(!shown(&h, "12.3 of 80.0 MB"));
}

/// The site told of 900.1.0.
#[test]
fn a_package_older_than_the_notice_is_told() {
    const TOLD: &str = "told of version 900.1.0, but the package it gave is version 900.0.0";
    assert!(shown(&at(Some(State::Ready("900.0.0".into()))), TOLD));
    for as_told in ["900.1.0", "900.2.0"] {
        let h = at(Some(State::Ready(as_told.into())));
        assert!(!shown(&h, "told of version"), "{as_told}");
    }
}

#[test]
fn what_went_wrong_is_told_with_the_way_by_hand() {
    let mut h = live();
    let failed = State::Failed(Why::Folder("read only".into()));
    h.state_mut().set_update(KEY, Some(failed));
    h.run_steps(5);
    assert!(shown(&h, "read only") && !shown(&h, "Download"));
    press(&mut h, "Messages");
    assert!(shown(&h, "Download"));
}

#[test]
fn before_the_restart_unsaved_work_is_asked_for() {
    let mut h = at(Some(State::Ready("900.1.0".into())));
    h.state_mut().session.close_notices();
    rectangle_sketch(&mut h);
    h.state_mut().session.open_notices();
    h.run_steps(3);
    press(&mut h, "Restart Now");
    assert!(h.state().update_leaves() && !h.state().session.quit);
    h.state_mut()
        .session
        .answer(kangal_core::session::Answer::Cancel);
    h.run_steps(3);
    assert!(!h.state().update_leaves() && !h.state().session.quit);
}
