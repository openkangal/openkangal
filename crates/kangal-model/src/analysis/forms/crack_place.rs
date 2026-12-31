// SPDX-License-Identifier: AGPL-3.0-or-later
//! Crack Place: where in the part a crack is and which way it opens, a load
//! of the studies of cracks (docs/design/cracks.md, "In a part").

use super::{always, LoadForm, Setting, Symbol, Takes};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

/// mm; further out there is no part.
const FAR: f64 = 1e6;

const fn coordinate(id: &'static str, key: &'static str) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity: Q::Length,
            usual: 0.0,
            least: -FAR,
            most: FAR,
        },
        when: |s| s.chosen("at") == "point",
    }
}

/// Of both studies of cracks: does what presses on the wall stand in the
/// crack too, and how much.
pub(super) const ENTERS: Setting = Setting {
    id: "enters",
    key: "f_ana_crack_enters",
    takes: Takes::Choice {
        ids: &["no", "wall", "typed"],
        keys: &[
            "ana_crack_enters_not",
            "ana_crack_enters_wall",
            "ana_crack_enters_typed",
        ],
        usual: 0,
    },
    when: always,
};

pub(super) const ENTERING: Setting = Setting {
    id: "entering",
    key: "f_ana_crack_entering",
    takes: Takes::Number {
        quantity: Q::Pressure,
        usual: 1.0,
        least: 0.0,
        most: 1e5,
    },
    when: |s| s.chosen("enters") == "typed",
};

pub static CRACK_PLACE: LoadForm = LoadForm {
    id: "crack_place",
    base: "Crack Place",
    command: "ana_crack_place",
    faces: FacesNeeded::Some,
    settings: &[
        Setting {
            id: "at",
            key: "f_ana_crack_at",
            takes: Takes::Choice {
                ids: &["hardest", "point"],
                keys: &["ana_crack_hardest", "ana_crack_point"],
                usual: 0,
            },
            when: always,
        },
        coordinate("x", "f_ana_crack_x"),
        coordinate("y", "f_ana_crack_y"),
        coordinate("z", "f_ana_crack_z"),
        Setting {
            id: "opens",
            key: "f_ana_crack_opens",
            takes: Takes::Choice {
                ids: &["pulled", "x", "y", "z"],
                keys: &[
                    "ana_crack_pulled",
                    "ana_toward_x",
                    "ana_toward_y",
                    "ana_toward_z",
                ],
                usual: 0,
            },
            when: always,
        },
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_crack_case",
};
