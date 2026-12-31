// SPDX-License-Identifier: AGPL-3.0-or-later
//! Battery Safety study: does heating that feeds itself in one cell go over
//! to the others?

use super::{asked, choice, count, number, over, part, warmth, BATTERY_CELLS, TIME, ZERO};
use crate::analysis::forms::{Moves, Settings, StudyForm, TableForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "battery_safety";

fn from_one(s: &Settings) -> bool {
    s.chosen("begins") == "one"
}

fn has_barrier(s: &Settings) -> bool {
    s.chosen("between") == "barrier"
}

pub static BATTERY_SAFETY: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Battery Safety",
        family: Family::Heat,
        question: "map_ask_battery_safety",
        command: "ana_case_battery_safety",
        prompt: "prompt_ana_case_battery_safety",
        basis: Basis::Own,
        loads: Some(|l| l.is_form(BATTERY_CELLS.id)),
        needs_load: Some((|l| l.is_form(BATTERY_CELLS.id), "ana_missing_battery_cells")),
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "ran_away")),
            SensorKind::Form(Watched::new(ID, "next")),
            SensorKind::Form(Watched::new(ID, "may_pass")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        choice(
            "begins",
            "f_ana_safety_begins",
            &["one", "oven"],
            &["ana_safety_one", "ana_safety_oven"],
        ),
        asked(
            count("first", "f_ana_safety_first", [1, 1, 100_000]),
            from_one,
        ),
        asked(
            number("power", "f_ana_safety_power", Q::Power, [40.0, 1e-3, 1e6]),
            from_one,
        ),
        warmth("start", "f_ana_safety_start", ZERO + 25.0),
        warmth("around", "f_ana_safety_around", ZERO + 25.0),
        part("charge", "f_ana_safety_charge", 1.0),
        // J of a cell; 0: by the rule of the study.
        number("heat", "f_ana_safety_heat", Q::Energy, [0.0, 0.0, 1e12]),
        choice(
            "between",
            "f_ana_safety_between",
            &["air", "barrier"],
            &["ana_safety_air", "ana_safety_barrier"],
        ),
        // W/(m·K).
        asked(
            number(
                "conducts",
                "f_ana_safety_conducts",
                Q::Real,
                [0.05, 1e-4, 500.0],
            ),
            has_barrier,
        ),
        number("reach", "f_ana_safety_reach", Q::Length, [10.0, 0.0, 1e3]),
        number(
            "film",
            "f_ana_safety_film",
            Q::HeatTransfer,
            [7.0, 0.0, 1e5],
        ),
        part("emissivity", "f_ana_safety_emissivity", 0.8),
        number("time", "f_ana_safety_time", Q::Time, [7200.0, 1.0, 1e7]),
    ],
    list: None,
    joints: false,
    // Its load is made by the Battery Pack study.
    loads: &[&BATTERY_CELLS],
    fields: &[],
    tables: &[
        TableForm {
            id: "cells",
            name: "f_ana_safety_cells",
            columns: &[
                ("ana_col_battery_cell", Q::Real),
                // `-`: it did not.
                ("ana_col_safety_when", Q::Time),
                ("ana_col_battery_hottest", Q::Temperature),
                ("ana_col_safety_hottest_at", Q::Time),
            ],
            of_steps: false,
        },
        TableForm {
            id: "doubt",
            name: "f_ana_safety_doubt",
            columns: &[
                ("ana_col_safety_case", Q::Real),
                ("ana_col_safety_heats", Q::Real),
                ("ana_col_safety_passes", Q::Real),
                ("ana_col_safety_count", Q::Real),
                ("ana_col_safety_next", Q::Temperature),
            ],
            of_steps: false,
        },
    ],
    charts: &[over(
        "temperature",
        "f_ana_safety_chart",
        TIME,
        ("ana_axis_battery_temperature", Q::Temperature),
    )],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    numbers: &[
        told(
            "ran_away",
            "ana_safety_ran_away",
            "Cells that Ran Away",
            Q::Real,
        ),
        told(
            "hottest",
            "ana_safety_hottest",
            "Hottest Cell",
            Q::Temperature,
        ),
        told(
            "next",
            "ana_safety_next",
            "Hottest Cell that Held",
            Q::Temperature,
        ),
        told(
            "first_at",
            "ana_safety_first_at",
            "First Cell Runs Away",
            Q::Time,
        ),
        told(
            "passes",
            "ana_safety_passes",
            "Heat between Two Cells, W/K",
            Q::Real,
        ),
        told(
            "may_pass",
            "ana_safety_may_pass",
            "Heat that May Pass, W/K",
            Q::Real,
        ),
        told("heat", "ana_safety_heat", "Heat of One Cell", Q::Energy),
    ],
    fields: &[Shown::Temperature],
    step: Some(("ana_axis_battery_time", Q::Time)),
};
