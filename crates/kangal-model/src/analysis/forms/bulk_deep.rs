// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Bulk Flow study asks for beside pushing and rubbing: what holds
//! grains together, larger ones that stand for many, heat, breaking, fibres,
//! walls that wear away and friction out of a heap
//! (docs/design/bulk-grains-in-depth.md).

use super::particles::{count, number};
use super::{always, LoadForm, Setting, Settings, Symbol, Takes};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

/// The name of its load in files.
pub const WARM_WALL: &str = "grain_warm_wall";

/// What a study of an older file did not ask for.
pub(super) const LATER: &[&str] = &[
    "hold",
    "water",
    "tension",
    "wetting",
    "viscosity",
    "true_young",
    "coarser",
    "heat",
    "conductivity",
    "capacity",
    "fill_temperature",
    "inflow_temperature",
    "gas_temperature",
    "gas_exchange",
    "gas_conductivity",
    "heat_until",
    "breaks",
    "stone_energy",
    "stone_size",
    "stone_power",
    "stone_spread",
    "stone_finest",
    "stone_grows",
    "stone_tires",
    "bond_young",
    "bond_strength",
    "rounds",
    "heap",
];

/// The places in the choices `shape` and `hold`.
const FIBRE: f64 = 4.0;
const DAMP: f64 = 2.0;
/// K.
const ROOM: f64 = 293.15;

fn is_damp(s: &Settings) -> bool {
    s.get("hold") == DAMP
}

fn is_warm(s: &Settings) -> bool {
    s.is_on("heat")
}

fn breaks(s: &Settings) -> bool {
    s.is_on("breaks")
}

const fn asked(when: fn(&Settings) -> bool, of: Setting) -> Setting {
    Setting { when, ..of }
}

const fn switch(id: &'static str, key: &'static str) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(false),
        when: always,
    }
}

pub(super) const HOLD: Setting = Setting {
    id: "hold",
    key: "f_ana_grain_hold",
    takes: Takes::Choice {
        ids: &["pull", "soft", "damp"],
        keys: &["ana_grain_pull", "ana_grain_soft", "ana_grain_damp"],
        usual: 0,
    },
    when: always,
};
pub(super) const WATER: [Setting; 4] = [
    asked(
        is_damp,
        number("water", "f_ana_grain_water", Q::Real, [1.0, 0.001, 50.0]),
    ),
    asked(
        is_damp,
        number(
            "tension",
            "f_ana_grain_tension",
            Q::Real,
            [0.072, 1e-4, 10.0],
        ),
    ),
    asked(
        is_damp,
        number("wetting", "f_ana_grain_wetting", Q::Real, [0.0, 0.0, 50.0]),
    ),
    asked(
        is_damp,
        number(
            "viscosity",
            "f_ana_grain_viscosity",
            Q::Real,
            [1.0, 0.0, 1e6],
        ),
    ),
];
pub(super) const TRUE_YOUNG: Setting = number(
    "true_young",
    "f_ana_grain_true_young",
    Q::Pressure,
    [0.0, 0.0, 1e6],
);
pub(super) const COARSER: Setting =
    number("coarser", "f_ana_grain_coarser", Q::Real, [1.0, 1.0, 50.0]);
pub(super) const HEAT: [Setting; 9] = [
    switch("heat", "f_ana_grain_heat"),
    asked(
        is_warm,
        number(
            "conductivity",
            "f_ana_grain_conductivity",
            Q::Real,
            [1.0, 1e-4, 1e4],
        ),
    ),
    asked(
        is_warm,
        number(
            "capacity",
            "f_ana_grain_holds_heat",
            Q::Real,
            [800.0, 1.0, 1e5],
        ),
    ),
    asked(
        is_warm,
        number(
            "fill_temperature",
            "f_ana_grain_fill_temperature",
            Q::Temperature,
            [ROOM, 1.0, 3000.0],
        ),
    ),
    asked(
        is_warm,
        number(
            "inflow_temperature",
            "f_ana_grain_inflow_temperature",
            Q::Temperature,
            [ROOM, 1.0, 3000.0],
        ),
    ),
    asked(
        is_warm,
        number(
            "gas_temperature",
            "f_ana_grain_gas_temperature",
            Q::Temperature,
            [ROOM, 1.0, 3000.0],
        ),
    ),
    asked(
        is_warm,
        number(
            "gas_exchange",
            "f_ana_grain_gas_exchange",
            Q::Real,
            [0.0, 0.0, 1e5],
        ),
    ),
    asked(
        is_warm,
        number(
            "gas_conductivity",
            "f_ana_grain_gas_conductivity",
            Q::Real,
            [0.026, 0.0, 10.0],
        ),
    ),
    asked(
        is_warm,
        number(
            "heat_until",
            "f_ana_grain_heat_until",
            Q::Time,
            [0.0, 0.0, 1e7],
        ),
    ),
];
/// Quartz, out of drop tests.
pub(super) const BREAKS: [Setting; 8] = [
    switch("breaks", "f_ana_grain_breaks"),
    asked(
        breaks,
        number(
            "stone_energy",
            "f_ana_stone_energy",
            Q::Real,
            [43.4, 1e-3, 1e6],
        ),
    ),
    asked(
        breaks,
        number(
            "stone_size",
            "f_ana_stone_size",
            Q::Length,
            [3.48, 1e-3, 1e4],
        ),
    ),
    asked(
        breaks,
        number(
            "stone_power",
            "f_ana_stone_power",
            Q::Real,
            [1.61, 0.01, 5.0],
        ),
    ),
    asked(
        breaks,
        number(
            "stone_spread",
            "f_ana_stone_spread",
            Q::Real,
            [0.4, 0.01, 3.0],
        ),
    ),
    asked(
        breaks,
        number(
            "stone_finest",
            "f_ana_stone_finest",
            Q::Real,
            [38.8, 0.1, 100.0],
        ),
    ),
    asked(
        breaks,
        number(
            "stone_grows",
            "f_ana_stone_grows",
            Q::Real,
            [0.018, 1e-5, 10.0],
        ),
    ),
    asked(
        breaks,
        number(
            "stone_tires",
            "f_ana_stone_tires",
            Q::Real,
            [5.0, 1.0, 20.0],
        ),
    ),
];
pub(super) const BOND: [Setting; 2] = [
    asked(
        |s| s.get("shape") == FIBRE,
        number(
            "bond_young",
            "f_ana_bond_young",
            Q::Pressure,
            [1000.0, 1e-3, 1e6],
        ),
    ),
    asked(
        |s| s.get("shape") == FIBRE,
        number(
            "bond_strength",
            "f_ana_bond_strength",
            Q::Pressure,
            [50.0, 1e-6, 1e6],
        ),
    ),
];
pub(super) const ROUNDS: Setting = asked(
    |s| s.get("wear_rate") > 0.0,
    count("rounds", "f_ana_wear_rounds", [0, 0, 20]),
);
/// 0: it is not looked for.
pub(super) const HEAP: Setting = number("heap", "f_ana_grain_heap", Q::Real, [0.0, 0.0, 60.0]);

/// A part that stays as warm as it is told.
pub(super) static WARM_WALL_LOAD: LoadForm = LoadForm {
    id: WARM_WALL,
    base: "Warm Wall",
    command: "ana_grain_warm_wall",
    faces: FacesNeeded::Some,
    settings: &[number(
        "temperature",
        "f_ana_grain_wall_temperature",
        Q::Temperature,
        [373.15, 1.0, 3000.0],
    )],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_bulk_case",
};
