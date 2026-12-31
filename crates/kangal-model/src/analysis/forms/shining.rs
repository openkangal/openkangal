// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shining Wall: how much light some walls of a flow send out and take up
//! (docs/design/flow-shine.md). It belongs to the flows, which have code of their own.

use super::{always, LoadForm, Setting, Symbol, Takes};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

const fn part(id: &'static str, key: &'static str, usual: f64) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity: Q::Real,
            usual,
            least: 0.0,
            most: 1.0,
        },
        when: always,
    }
}

pub static SHINING_WALL: LoadForm = LoadForm {
    id: "shining_wall",
    base: "Shining Wall",
    command: "ana_shining_wall",
    faces: FacesNeeded::Some,
    settings: &[
        part("gives", "f_ana_shine_gives", 0.9),
        // White paint takes up little of the sun and sends out much; bare metal the other way.
        Setting {
            id: "sun",
            key: "f_ana_shine_in_sun",
            takes: Takes::Choice {
                ids: &["same", "own"],
                keys: &["ana_shine_sun_same", "ana_shine_sun_own"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: |s| s.chosen("sun") == "own",
            ..part("takes", "f_ana_sun_takes", 0.3)
        },
    ],
    idle_without: &[],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_flow",
};
