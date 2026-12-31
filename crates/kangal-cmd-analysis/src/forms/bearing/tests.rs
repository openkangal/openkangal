// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings a bearing of the library gives, and how they are read.

use super::library::sizes;
use crate::analysis::{Filled, StudyKind, PLAIN_BEARING, ROLLING_BEARING};
use crate::forms::presets::Offered;

/// Every bearing of the list is taken as a whole, and is the one shown.
#[test]
fn every_size_fills_the_settings() {
    let usual = StudyKind::Form(Filled::usual(&ROLLING_BEARING));
    let offered = Offered::of(usual).unwrap();
    assert_eq!(offered.all.len(), sizes().len());
    assert!(offered.all.len() > 50);
    for (i, preset) in offered.all.iter().enumerate() {
        let kind = offered.filled(usual, i);
        let own = kind.form().unwrap().settings;
        for (id, v) in &preset.set {
            assert_eq!(own.get(id), *v, "{}: {id}", preset.name);
        }
        let shown = offered.chosen(kind).unwrap();
        assert_eq!(offered.all[shown].set, preset.set, "{}", preset.name);
    }
}

#[test]
fn a_ball_that_is_typed_is_no_size_of_the_list() {
    let usual = Filled::usual(&ROLLING_BEARING);
    let own = StudyKind::Form(usual.with("element", 7.123).unwrap());
    let offered = Offered::of(own).unwrap();
    assert_eq!(offered.chosen(own), None);
    let plain = StudyKind::Form(Filled::usual(&PLAIN_BEARING));
    assert!(Offered::of(plain).is_none());
}
