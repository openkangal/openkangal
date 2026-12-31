// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weld Root: a seam that is not welded through and may crack from inside,
//! a load of the Weld Fatigue study (docs/design/weld-fatigue.md, "Roots").

use super::weld_fatigue::{choice, number};
use super::{FacesNeeded, LoadForm, Setting, Settings, Symbol, Takes};
use crate::units::Quantity as Q;

fn is_typed(s: &Settings) -> bool {
    s.chosen("carries") == "typed"
}

pub static WELD_ROOT: LoadForm = LoadForm {
    id: "weld_root",
    base: "Weld Root",
    command: "ana_weld_root",
    faces: FacesNeeded::None,
    settings: &[
        choice(
            "carries",
            "f_ana_root_carries",
            &["welds", "typed"],
            &["ana_root_welds", "ana_root_typed"],
        ),
        Setting {
            id: "weld",
            key: "f_ana_root_weld",
            takes: Takes::Count {
                usual: 0,
                least: 0,
                most: 999,
            },
            when: |s| !is_typed(s),
        },
        Setting {
            when: is_typed,
            ..number("across", "f_ana_root_across", Q::Real, [100.0, 0.0, 1e9])
        },
        Setting {
            when: is_typed,
            ..number("along", "f_ana_root_along", Q::Real, [0.0, 0.0, 1e9])
        },
        number("throat", "f_ana_root_throat", Q::Length, [0.0, 0.0, 1e3]),
        choice(
            "sides",
            "f_ana_root_sides",
            &["two", "one"],
            &["ana_root_two", "ana_root_one"],
        ),
        number("through", "f_ana_root_through", Q::Real, [0.0, 0.0, 0.95]),
        Setting {
            when: |s| s.get("through") > 0.0,
            ..number("plate", "f_ana_root_plate", Q::Length, [10.0, 0.1, 1e4])
        },
        choice(
            "class",
            "f_ana_root_class",
            &["root", "own"],
            &["ana_root_36", "ana_toe_own"],
        ),
        Setting {
            when: |s| s.chosen("class") == "own",
            ..number(
                "own_class",
                "f_ana_toe_own_class",
                Q::Pressure,
                [36.0, 1.0, 1000.0],
            )
        },
        number(
            "shear_class",
            "f_ana_toe_shear_class",
            Q::Pressure,
            [80.0, 0.0, 1000.0],
        ),
        number("raised", "f_ana_toe_raised", Q::Real, [1.0, 1.0, 10.0]),
    ],
    idle_without: &["across", "along"],
    symbol: Symbol::None,
    no_study: "err_ana_no_weld_case",
};
