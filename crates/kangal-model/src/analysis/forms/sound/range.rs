// SPDX-License-Identifier: AGPL-3.0-or-later
//! At which frequencies a study of sound answers, and how its levels count.

use super::number;
use crate::analysis::forms::{always, Setting, Takes};
use crate::units::Quantity as Q;

/// Hz.
const HIGHEST: f64 = 1e6;

pub(super) const FROM: Setting = number(
    "from",
    "f_ana_sound_from",
    Q::Frequency,
    [50.0, 0.1, HIGHEST],
);

pub(super) const TO: Setting = number("to", "f_ana_sound_to", Q::Frequency, [1000.0, 0.1, HIGHEST]);

pub(super) const SPACING: Setting = Setting {
    id: "spacing",
    key: "f_ana_sound_spacing",
    takes: Takes::Choice {
        ids: &["even", "thirds"],
        keys: &["ana_sound_even", "ana_sound_thirds"],
        usual: 0,
    },
    when: always,
};

pub(super) const STEPS: Setting = Setting {
    id: "steps",
    key: "f_ana_sound_steps",
    takes: Takes::Count {
        usual: 200,
        least: 2,
        most: 5000,
    },
    when: |s| s.chosen("spacing") == "even",
};

pub(super) const WEIGHTED: Setting = Setting {
    id: "weighted",
    key: "f_ana_sound_weighted",
    takes: Takes::Switch(false),
    when: always,
};
