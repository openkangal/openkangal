// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blown Surface: a plate, rod, ball or bore whose film follows from the
//! speed of what flows along it.

use super::fluid::{CAPACITY, CONDUCTIVITY, DENSITY, VISCOSITY};
use super::{choice, number, Q};
use crate::analysis::forms::{LoadForm, Setting, Settings, Symbol};
use crate::analysis::FacesNeeded;

const ROOM: f64 = 293.15;

fn is_plate(s: &Settings) -> bool {
    matches!(s.chosen("shape"), "plate" | "stirred")
}

fn is_bore(s: &Settings) -> bool {
    s.chosen("shape") == "bore"
}

pub(super) const ID: &str = "blown_surface";

pub static BLOWN_SURFACE: LoadForm = LoadForm {
    id: ID,
    base: "Blown Surface",
    command: "ana_blown_surface",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "shape",
            "f_ana_blown_shape",
            &["plate", "stirred", "rod", "ball", "bore"],
            &[
                "ana_blown_plate",
                "ana_blown_stirred",
                "ana_blown_rod",
                "ana_blown_ball",
                "ana_blown_bore",
            ],
        ),
        // m/s
        number("speed", "f_ana_blown_speed", Q::Real, [5.0, 1e-6, 1e3]),
        Setting {
            when: is_plate,
            ..number("along", "f_ana_blown_along", Q::Length, [100.0, 1e-3, 1e6])
        },
        Setting {
            when: |s| !is_plate(s),
            ..number(
                "diameter",
                "f_ana_blown_diameter",
                Q::Length,
                [20.0, 1e-3, 1e6],
            )
        },
        // From the mouth of a bore; 0: far inside.
        Setting {
            when: is_bore,
            ..number("length", "f_ana_turn_length", Q::Length, [0.0, 0.0, 1e6])
        },
        number(
            "around",
            "f_ana_turn_around",
            Q::Temperature,
            [ROOM, 1.0, 5000.0],
        ),
        // The formulas take the fluid at the mean of the two.
        number(
            "wall",
            "f_ana_blown_wall",
            Q::Temperature,
            [323.15, 1.0, 5000.0],
        ),
        choice(
            "fluid",
            "f_ana_wall_fluid",
            &["air", "own", "water"],
            &["ana_medium_air", "ana_medium_own", "ana_medium_water"],
        ),
        Setting {
            when: |s| s.chosen("fluid") == "air",
            ..number(
                "above_sea",
                "f_ana_blown_above_sea",
                Q::Real,
                [0.0, 0.0, 11_000.0],
            )
        },
        DENSITY,
        VISCOSITY,
        CONDUCTIVITY,
        CAPACITY,
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_heat",
};
