// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flame study: how hot a gas flame gets, what is in its smoke, how fast it
//! runs and when it goes out, from fuel and air alone, without a mesh
//! (docs/design/burning.md).

use super::{always, ChartForm, Moves, Setting, Settings, StudyForm, TableForm, Takes};
use super::{Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{SensorKind, StudyKind};
use crate::units::Quantity as Q;

const ID: &str = "flame";
/// 25 °C.
const ROOM: f64 = 298.15;

const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity,
            usual,
            least,
            most,
        },
        when: always,
    }
}

const fn switch(id: &'static str, key: &'static str) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(false),
        when: has_rates,
    }
}

/// Does it burn by the steps of a file? Kerosene is no gas of such a file.
pub(in crate::analysis) fn by_scheme(s: &Settings) -> bool {
    s.is_on("scheme") && s.chosen("fuel") != "kerosene"
}

/// When a gas ignites and when a flame goes out is known for these fuels alone, or by the
/// steps of a file.
fn has_rates(s: &Settings) -> bool {
    matches!(s.chosen("fuel"), "methane" | "propane") || by_scheme(s)
}

/// Does it follow gas on its way by the steps of a file?
fn follows(s: &Settings) -> bool {
    by_scheme(s) && s.is_on("ignites")
}

fn in_a_row(s: &Settings) -> bool {
    by_scheme(s) && s.is_on("chain")
}

/// What it asked for later than its first files (`Settings::stamp_with_later`).
const LATER: &[&str] = &["scheme", "nitric"];

/// One of the stirred vessels in a row.
const fn of_chain(id: &'static str, key: &'static str, quantity: Q, limits: [f64; 3]) -> Setting {
    Setting {
        when: in_a_row,
        ..number(id, key, quantity, limits)
    }
}

pub static FLAME: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Flame",
        family: Family::Flow,
        question: "map_ask_flame",
        command: "ana_case_flame",
        prompt: "prompt_ana_case_flame",
        basis: Basis::Numbers,
        // Nothing is asked of a material: there is no part in it.
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "temperature")),
            SensorKind::Form(Watched::new(ID, "monoxide")),
            SensorKind::Form(Watched::new(ID, "speed")),
            SensorKind::Form(Watched::new(ID, "shortest_stay")),
            SensorKind::Form(Watched::new(ID, "nitric")),
            SensorKind::Form(Watched::new(ID, "nitric_chain")),
            SensorKind::Form(Watched::new(ID, "soot")),
        ],
        first_sensors: 1,
        settings: |kind| match kind {
            StudyKind::Form(f) => f.stamp_with_later(LATER),
            _ => String::new(),
        },
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "fuel",
            key: "f_ana_flame_fuel",
            takes: Takes::Choice {
                ids: &["methane", "propane", "hydrogen", "kerosene"],
                keys: &[
                    "ana_fuel_methane",
                    "ana_fuel_propane",
                    "ana_fuel_hydrogen",
                    "ana_fuel_kerosene",
                ],
                usual: 0,
            },
            when: always,
        },
        number(
            "air_ratio",
            "f_ana_flame_air_ratio",
            Q::Real,
            [1.2, 0.35, 50.0],
        ),
        number("oxygen", "f_ana_flame_oxygen", Q::Real, [21.0, 5.0, 100.0]),
        number(
            "fuel_temperature",
            "f_ana_flame_fuel_temperature",
            Q::Temperature,
            [ROOM, 273.15, 1500.0],
        ),
        number(
            "air_temperature",
            "f_ana_flame_air_temperature",
            Q::Temperature,
            [ROOM, 200.0, 1500.0],
        ),
        number(
            "pressure",
            "f_ana_flame_pressure",
            Q::Pressure,
            [0.101_325, 1e-3, 10.0],
        ),
        number("lost", "f_ana_flame_lost", Q::Real, [0.0, 0.0, 90.0]),
        number(
            "power",
            "f_ana_flame_power",
            Q::Power,
            [10_000.0, 1.0, 1e10],
        ),
        // Its speed was measured for all of the fuels.
        Setting {
            when: always,
            ..switch("front", "f_ana_flame_front")
        },
        switch("stirred", "f_ana_flame_stirred"),
        Setting {
            when: |s| has_rates(s) && s.is_on("stirred"),
            ..number("stay", "f_ana_flame_stay", Q::Time, [0.01, 1e-6, 100.0])
        },
        switch("ignites", "f_ana_flame_ignites"),
        Setting {
            when: |s| {
                let asked = ["stirred", "ignites"].iter().any(|id| s.is_on(id));
                // The flat flame has rates of its own in any case.
                let own = s.is_on("front") || (asked && !by_scheme(s));
                s.chosen("fuel") == "methane" && own
            },
            id: "steps",
            key: "f_ana_flame_steps",
            takes: Takes::Choice {
                ids: &["two", "one"],
                keys: &["ana_flame_two_steps", "ana_flame_one_step"],
                usual: 0,
            },
        },
        Setting {
            when: |s| s.chosen("fuel") != "kerosene",
            ..switch("scheme", "f_ana_flame_by_scheme")
        },
        Setting {
            when: follows,
            ..number(
                "within",
                "f_ana_flame_within",
                Q::Time,
                [1.0, 1e-6, 10_000.0],
            )
        },
        Setting {
            id: "keeps",
            key: "f_ana_flame_keeps",
            takes: Takes::Choice {
                ids: &["pressure", "volume"],
                keys: &["ana_flame_keeps_pressure", "ana_flame_keeps_volume"],
                usual: 0,
            },
            when: follows,
        },
        Setting {
            when: follows,
            ..switch("soot", "f_ana_flame_soot")
        },
        Setting {
            when: by_scheme,
            ..switch("chain", "f_ana_flame_chain")
        },
        of_chain(
            "first_air",
            "f_ana_flame_first_air",
            Q::Real,
            [40.0, 1.0, 100.0],
        ),
        of_chain(
            "second_air",
            "f_ana_flame_second_air",
            Q::Real,
            [30.0, 0.0, 99.0],
        ),
        of_chain(
            "goes_back",
            "f_ana_flame_goes_back",
            Q::Real,
            [0.0, 0.0, 80.0],
        ),
        of_chain(
            "first_stay",
            "f_ana_flame_first_stay",
            Q::Time,
            [0.005, 1e-6, 100.0],
        ),
        of_chain(
            "second_stay",
            "f_ana_flame_second_stay",
            Q::Time,
            [0.005, 1e-6, 100.0],
        ),
        of_chain(
            "third_stay",
            "f_ana_flame_third_stay",
            Q::Time,
            [0.01, 1e-6, 100.0],
        ),
        Setting {
            when: |s| by_scheme(s) && (s.is_on("ignites") || s.is_on("stirred")),
            ..switch("drives", "f_ana_flame_drives")
        },
        Setting {
            when: always,
            ..switch("nitric", "f_ana_flame_nitric")
        },
        Setting {
            when: |s| s.is_on("nitric"),
            ..number(
                "hot_stay",
                "f_ana_flame_hot_stay",
                Q::Time,
                [0.01, 1e-7, 10_000.0],
            )
        },
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "smoke",
            name: "f_ana_flame_smoke",
            columns: &[
                ("ana_col_gas", Q::Real),
                ("ana_col_gas_share", Q::Real),
                ("ana_col_gas_dry", Q::Real),
                ("ana_col_gas_mass", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "vessels",
            name: "f_ana_flame_vessels",
            columns: &[
                ("ana_col_vessel", Q::Real),
                ("ana_flame_temperature", Q::Temperature),
                // Parts in a million of the dry gas.
                ("ana_col_monoxide", Q::Real),
                ("ana_col_nitric", Q::Real),
                // Litres.
                ("ana_col_vessel_room", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "driving",
            name: "f_ana_flame_driving",
            columns: &[
                ("ana_col_step", Q::Real),
                ("ana_col_step_went", Q::Real),
                ("ana_col_step_slope", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "over_air",
            name: "f_ana_flame_over_air",
            x: ("f_ana_flame_air_ratio", Q::Real),
            y: ("ana_flame_temperature", Q::Temperature),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "gases_over_air",
            name: "f_ana_flame_gases_over_air",
            x: ("f_ana_flame_air_ratio", Q::Real),
            y: ("ana_col_gas_share", Q::Real),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "through_front",
            name: "f_ana_flame_through_front",
            x: ("ana_axis_through_front", Q::Length),
            y: ("ana_flame_temperature", Q::Temperature),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "igniting",
            name: "f_ana_flame_igniting",
            x: ("ana_axis_flame_time", Q::Time),
            y: ("ana_flame_temperature", Q::Temperature),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "gases_igniting",
            name: "f_ana_flame_gases_igniting",
            x: ("ana_axis_flame_time", Q::Time),
            y: ("ana_col_gas_share", Q::Real),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "soot_igniting",
            name: "f_ana_flame_soot_igniting",
            x: ("ana_axis_flame_time", Q::Time),
            y: ("ana_axis_soot", Q::Real),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "temperature",
            "ana_flame_temperature",
            "Flame Temperature",
            Q::Temperature,
        ),
        told("whole", "ana_flame_whole", "Whole Burning", Q::Temperature),
        // Parts in a million of the dry smoke.
        told("monoxide", "ana_flame_monoxide", "Carbon Monoxide", Q::Real),
        // kg/s
        told("fuel_rate", "ana_flame_fuel_rate", "Fuel", Q::Real),
        told("air_rate", "ana_flame_air_rate", "Air", Q::Real),
        // m³/s
        told("smoke_rate", "ana_flame_smoke_rate", "Smoke", Q::Real),
        told("speed", "ana_flame_speed", "Flame Speed", Q::Velocity),
        told(
            "thickness",
            "ana_flame_thickness",
            "Flame Thickness",
            Q::Length,
        ),
        told(
            "shortest_stay",
            "ana_flame_shortest_stay",
            "Shortest Stay",
            Q::Time,
        ),
        told(
            "stirred_temperature",
            "ana_flame_stirred_temperature",
            "Temperature in the Vessel",
            Q::Temperature,
        ),
        // Percent.
        told("burnt", "ana_flame_burnt", "Fuel Burnt", Q::Real),
        told("ignition", "ana_flame_ignition", "Ignites After", Q::Time),
        // Parts in a million of the dry smoke.
        told("nitric", "ana_flame_nitric", "Nitric Oxide", Q::Real),
        told(
            "nitric_most",
            "ana_flame_nitric_most",
            "Nitric Oxide at Rest",
            Q::Real,
        ),
        told(
            "nitric_vessel",
            "ana_flame_nitric_vessel",
            "Nitric Oxide in the Vessel",
            Q::Real,
        ),
        told(
            "nitric_chain",
            "ana_flame_nitric_chain",
            "Nitric Oxide behind the Vessels",
            Q::Real,
        ),
        // mg/m³
        told("soot", "ana_flame_soot", "Soot", Q::Real),
        // nm
        told(
            "soot_across",
            "ana_flame_soot_across",
            "Size of the Soot",
            Q::Real,
        ),
    ],
    fields: &[],
    step: None,
};
