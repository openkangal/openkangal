// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boiling Wall: a liquid that boils on warm faces.

use super::{choice, number, Q};
use crate::analysis::forms::{LoadForm, Setting, Settings, Symbol};
use crate::analysis::FacesNeeded;

fn is_own(s: &Settings) -> bool {
    s.chosen("liquid") == "own"
}

const fn own(setting: Setting) -> Setting {
    Setting {
        when: is_own,
        ..setting
    }
}

pub static BOILING_WALL: LoadForm = LoadForm {
    id: "boiling_wall",
    base: "Boiling Wall",
    command: "ana_boiling_wall",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "liquid",
            "f_ana_boiling_liquid",
            &["water", "own"],
            &["ana_medium_water", "ana_medium_own"],
        ),
        // Absolute.
        Setting {
            when: |s| !is_own(s),
            ..number(
                "pressure",
                "f_ana_boiling_pressure",
                Q::Pressure,
                [0.101_325, 0.01, 1.5],
            )
        },
        number(
            "around",
            "f_ana_boiling_around",
            Q::Temperature,
            [373.12, 1.0, 5000.0],
        ),
        number(
            "film",
            "f_ana_boiling_film",
            Q::HeatTransfer,
            [800.0, 0.0, 1e7],
        ),
        choice(
            "surface",
            "f_ana_boiling_surface",
            &["steel", "copper", "brass", "own"],
            &[
                "ana_boiling_steel",
                "ana_boiling_copper",
                "ana_boiling_brass",
                "ana_medium_own",
            ],
        ),
        Setting {
            when: |s| s.chosen("surface") == "own",
            ..number(
                "factor",
                "f_ana_boiling_factor",
                Q::Real,
                [0.013, 1e-3, 0.1],
            )
        },
        own(number(
            "exponent",
            "f_ana_boiling_exponent",
            Q::Real,
            [1.7, 0.5, 3.0],
        )),
        own(number(
            "boils",
            "f_ana_boiling_boils",
            Q::Temperature,
            [351.4, 1.0, 5000.0],
        )),
        own(number(
            "density",
            "f_ana_boiling_density",
            Q::Density,
            [757.0, 1.0, 25_000.0],
        )),
        own(number(
            "vapour_density",
            "f_ana_boiling_vapour_density",
            Q::Density,
            [1.44, 1e-6, 1000.0],
        )),
        // kJ/kg
        own(number(
            "latent",
            "f_ana_boiling_latent",
            Q::Real,
            [846.0, 0.1, 1e5],
        )),
        // mN/m
        own(number(
            "tension",
            "f_ana_boiling_tension",
            Q::Real,
            [17.7, 1e-3, 1e4],
        )),
        // mPa·s
        own(number(
            "viscosity",
            "f_ana_boiling_viscosity",
            Q::Real,
            [0.428, 1e-6, 1e6],
        )),
        own(number(
            "conductivity",
            "f_ana_boiling_conductivity",
            Q::Real,
            [0.17, 1e-6, 1e4],
        )),
        own(number(
            "capacity",
            "f_ana_boiling_capacity",
            Q::Real,
            [3000.0, 1.0, 1e5],
        )),
    ],
    idle_without: &[],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_heat",
};
