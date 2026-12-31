// SPDX-License-Identifier: AGPL-3.0-or-later
//! Battery Pack study: drawn cells in rows under a load over time.

use super::{asked, choice, count, number, over, part, warmth, BATTERY_CELLS, TIME, ZERO};
use crate::analysis::forms::{
    always, Moves, Setting, Settings, StudyForm, TableForm, Takes, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "battery_pack";

/// The chart with the heat of each cell over time, W, a line for each by the
/// name of its body: studies of heat read it.
pub const HEAT_OF_CELLS: &str = "heat";

fn draws(s: &Settings, what: &[&str]) -> bool {
    what.contains(&s.chosen("draw"))
}

fn by_table(s: &Settings) -> bool {
    draws(s, &["current_table", "power_table"])
}

fn has_film(s: &Settings) -> bool {
    matches!(s.chosen("cooling"), "air" | "liquid")
}

fn is_cooled(s: &Settings) -> bool {
    s.chosen("cooling") != "none"
}

const fn milliohm(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Real, [usual, 0.0, 1e6])
}

pub static BATTERY_PACK: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Battery Pack",
        family: Family::Heat,
        question: "map_ask_battery_pack",
        command: "ana_case_battery_pack",
        prompt: "prompt_ana_case_battery_pack",
        basis: Basis::Own,
        loads: Some(|l| l.is_form(BATTERY_CELLS.id)),
        needs_load: Some((|l| l.is_form(BATTERY_CELLS.id), "ana_missing_battery_cells")),
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "warmest")),
            SensorKind::Form(Watched::new(ID, "lasts")),
            SensorKind::Form(Watched::new(ID, "energy")),
            SensorKind::Form(Watched::new(ID, "left")),
        ],
        first_sensors: 3,
        ..PLAIN
    },
    settings: &[
        count("beside", "f_ana_battery_beside", [1, 1, 10_000]),
        choice(
            "order",
            "f_ana_battery_order",
            &["picked", "x", "y", "z"],
            &[
                "ana_battery_as_picked",
                "ana_battery_along_x",
                "ana_battery_along_y",
                "ana_battery_along_z",
            ],
        ),
        milliohm("joint", "f_ana_battery_joint", 0.5),
        milliohm("rail", "f_ana_battery_rail", 0.0),
        asked(
            choice(
                "feed",
                "f_ana_battery_feed",
                &["one_end", "both_ends"],
                &["ana_battery_one_end", "ana_battery_both_ends"],
            ),
            |s| s.get("rail") > 0.0 && s.count("beside") > 1,
        ),
        milliohm("link", "f_ana_battery_link", 0.5),
        choice(
            "draw",
            "f_ana_battery_draw",
            &["rate", "current", "power", "current_table", "power_table"],
            &[
                "ana_battery_by_rate",
                "ana_battery_by_current",
                "ana_battery_by_power",
                "ana_battery_by_current_table",
                "ana_battery_by_power_table",
            ],
        ),
        asked(
            number("rate", "f_ana_battery_rate", Q::Real, [1.0, -100.0, 1000.0]),
            |s| draws(s, &["rate"]),
        ),
        asked(
            number(
                "current",
                "f_ana_battery_current",
                Q::Current,
                [10.0, -1e6, 1e6],
            ),
            |s| draws(s, &["current"]),
        ),
        asked(
            number("power", "f_ana_battery_power", Q::Power, [100.0, -1e9, 1e9]),
            |s| draws(s, &["power"]),
        ),
        Setting {
            id: "table",
            key: "f_ana_battery_table",
            takes: Takes::Table {
                x: "ana_axis_time",
                y: "ana_axis_battery_load",
            },
            when: by_table,
        },
        asked(
            Setting {
                id: "again",
                key: "f_ana_battery_again",
                takes: Takes::Switch(false),
                when: always,
            },
            by_table,
        ),
        number(
            "longest",
            "f_ana_battery_longest",
            Q::Time,
            [36_000.0, 0.1, 1e9],
        ),
        part("charge", "f_ana_battery_charge", 1.0),
        warmth("start", "f_ana_battery_start", ZERO + 25.0),
        choice(
            "cooling",
            "f_ana_battery_cooling",
            &["air", "plate", "liquid", "none"],
            &[
                "ana_battery_air",
                "ana_battery_plate",
                "ana_battery_liquid",
                "ana_battery_uncooled",
            ],
        ),
        asked(
            number(
                "film",
                "f_ana_battery_film",
                Q::HeatTransfer,
                [15.0, 0.0, 1e6],
            ),
            has_film,
        ),
        // K/W of each cell.
        asked(
            number(
                "contact",
                "f_ana_battery_contact",
                Q::Real,
                [2.0, 1e-4, 1e6],
            ),
            |s| s.chosen("cooling") == "plate",
        ),
        asked(
            warmth("coolant", "f_ana_battery_coolant", ZERO + 25.0),
            is_cooled,
        ),
        // W/K; 0: it does not get warmer.
        asked(
            number("carries", "f_ana_battery_carries", Q::Real, [0.0, 0.0, 1e9]),
            is_cooled,
        ),
    ],
    list: None,
    joints: false,
    loads: &[&BATTERY_CELLS],
    fields: &[],
    tables: &[
        TableForm {
            id: "cells",
            name: "f_ana_battery_cells",
            columns: &[
                ("ana_col_battery_cell", Q::Real),
                ("ana_col_battery_row", Q::Real),
                ("ana_col_battery_hottest", Q::Temperature),
                ("ana_col_battery_heat", Q::Power),
                ("ana_col_battery_given", Q::Real),
                ("ana_col_battery_left", Q::Real),
                ("ana_col_battery_most", Q::Current),
                ("ana_col_battery_lowest", Q::Voltage),
            ],
            of_steps: false,
        },
        TableForm {
            id: "energy",
            name: "f_ana_battery_energy",
            columns: &[
                ("ana_col_battery_where", Q::Real),
                ("ana_col_battery_energy", Q::Energy),
            ],
            of_steps: false,
        },
        TableForm {
            id: "constants",
            name: "f_ana_battery_constants",
            columns: &[
                ("ana_col_battery_constant", Q::Real),
                ("ana_col_battery_value", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        over(
            "voltage",
            "f_ana_battery_voltage_chart",
            TIME,
            ("ana_axis_battery_voltage", Q::Voltage),
        ),
        over(
            "current",
            "f_ana_battery_current_chart",
            TIME,
            ("ana_axis_battery_current", Q::Current),
        ),
        over(
            "charge",
            "f_ana_battery_charge_chart",
            TIME,
            ("ana_axis_battery_left", Q::Real),
        ),
        over(
            "temperature",
            "f_ana_battery_temperature_chart",
            TIME,
            ("ana_axis_battery_temperature", Q::Temperature),
        ),
        over(
            HEAT_OF_CELLS,
            "f_ana_battery_heat_chart",
            TIME,
            ("ana_axis_battery_heat", Q::Power),
        ),
    ],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("lasts", "ana_battery_lasts", "Time to the End", Q::Time),
        told("energy", "ana_battery_energy", "Energy Given", Q::Energy),
        told("given", "ana_battery_given", "Charge Given", Q::Real),
        told("left", "ana_battery_left", "Charge Left", Q::Real),
        told(
            "voltage",
            "ana_battery_end_voltage",
            "Voltage at the End",
            Q::Voltage,
        ),
        told(
            "warmest",
            "ana_battery_warmest",
            "Warmest Cell",
            Q::Temperature,
        ),
        told(
            "apart",
            "ana_battery_apart",
            "Warmest less Coolest Cell",
            Q::TemperatureDifference,
        ),
        told(
            "heat",
            "ana_battery_heat",
            "Mean Heat of the Cells",
            Q::Power,
        ),
        told(
            "uneven",
            "ana_battery_uneven",
            "Largest Current over its Share",
            Q::Real,
        ),
    ],
    fields: &[Shown::Temperature],
    step: Some(("ana_axis_battery_time", Q::Time)),
};
