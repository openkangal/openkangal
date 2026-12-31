// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cooled Wall: hot gas on one side, a coolant through many small holes, and
//! what it does once it is out.

use super::fluid::{is_air, CAPACITY, CONDUCTIVITY, DENSITY, FLUID, PRESSURE, VISCOSITY};
use super::turning::is_steady;
use super::{choice, number, OVER_TIME, Q};
use crate::analysis::forms::{LoadForm, Setting, Settings, Symbol};
use crate::analysis::FacesNeeded;

fn has_rows(s: &Settings) -> bool {
    s.chosen("covering") == "rows"
}

pub(super) const ID: &str = "cooled_wall";

pub static COOLED_WALL: LoadForm = LoadForm {
    id: ID,
    base: "Cooled Wall",
    command: "ana_cooled_wall",
    faces: FacesNeeded::Some,
    settings: &[
        OVER_TIME,
        Setting {
            when: is_steady,
            ..number(
                "gas_film",
                "f_ana_cooled_gas_film",
                Q::HeatTransfer,
                [500.0, 0.0, 1e7],
            )
        },
        Setting {
            when: is_steady,
            ..number(
                "gas",
                "f_ana_cooled_gas",
                Q::Temperature,
                [1273.15, 1.0, 5000.0],
            )
        },
        Setting {
            when: is_steady,
            ..number(
                "coolant",
                "f_ana_cooled_coolant",
                Q::Temperature,
                [473.15, 1.0, 5000.0],
            )
        },
        // kg/(m²·s) over the whole wall.
        Setting {
            when: is_steady,
            ..number("flux", "f_ana_cooled_flux", Q::Real, [2.0, 0.0, 1e5])
        },
        number("bore", "f_ana_cooled_bore", Q::Length, [0.8, 1e-3, 1e3]),
        number("length", "f_ana_cooled_length", Q::Length, [1.0, 1e-3, 1e4]),
        number("apart", "f_ana_cooled_apart", Q::Length, [5.0, 1e-3, 1e4]),
        choice(
            "covering",
            "f_ana_cooled_covering",
            &["rows", "given", "even", "none"],
            &[
                "ana_cooled_rows",
                "ana_cooled_given",
                "ana_cooled_even",
                "ana_cooled_none",
            ],
        ),
        Setting {
            when: |s| s.chosen("covering") == "given",
            ..number("share", "f_ana_cooled_share", Q::Real, [0.3, 0.0, 1.0])
        },
        Setting {
            when: has_rows,
            ..choice(
                "toward",
                "f_ana_cooled_toward",
                &["x", "y", "z", "neg_x", "neg_y", "neg_z"],
                &[
                    "ana_toward_x",
                    "ana_toward_y",
                    "ana_toward_z",
                    "ana_toward_neg_x",
                    "ana_toward_neg_y",
                    "ana_toward_neg_z",
                ],
            )
        },
        // kg/(m²·s) along the wall.
        Setting {
            when: has_rows,
            ..number(
                "gas_flux",
                "f_ana_cooled_gas_flux",
                Q::Real,
                [100.0, 1e-3, 1e6],
            )
        },
        // 0.05 behind a burner, 0.01 in a calm wind tunnel, 0.15 in a burner.
        Setting {
            when: has_rows,
            ..number("mixing", "f_ana_cooled_mixing", Q::Real, [0.05, 1e-3, 1.0])
        },
        FLUID,
        Setting {
            when: is_air,
            ..PRESSURE
        },
        DENSITY,
        VISCOSITY,
        CONDUCTIVITY,
        CAPACITY,
    ],
    idle_without: &[],
    symbol: Symbol::Into,
    no_study: "err_ana_no_heat",
};
