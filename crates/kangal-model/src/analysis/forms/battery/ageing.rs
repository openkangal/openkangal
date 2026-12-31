// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cell Ageing study: the capacity left after years of rest and use.

use super::{asked, choice, number, over, part, warmth, ZERO};
use crate::analysis::forms::{Moves, Settings, StudyForm, TableForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "cell_ageing";

fn is_nickel(s: &Settings) -> bool {
    s.chosen("law") == "nickel"
}

pub static CELL_AGEING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Cell Ageing",
        family: Family::Heat,
        question: "map_ask_cell_ageing",
        command: "ana_case_cell_ageing",
        prompt: "prompt_ana_case_cell_ageing",
        basis: Basis::Numbers,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "left")),
            SensorKind::Form(Watched::new(ID, "years")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        choice(
            "law",
            "f_ana_ageing_law",
            &["nickel", "iron_at_rest"],
            &["ana_ageing_nickel", "ana_ageing_iron"],
        ),
        warmth("warmth", "f_ana_ageing_warmth", ZERO + 35.0),
        asked(
            number(
                "voltage",
                "f_ana_ageing_voltage",
                Q::Voltage,
                [3.9, 3.0, 4.3],
            ),
            is_nickel,
        ),
        asked(part("charge", "f_ana_ageing_charge", 0.7), |s| {
            !is_nickel(s)
        }),
        asked(part("depth", "f_ana_ageing_depth", 0.5), is_nickel),
        asked(
            number("middle", "f_ana_ageing_middle", Q::Voltage, [3.7, 3.0, 4.3]),
            is_nickel,
        ),
        number("rounds", "f_ana_ageing_rounds", Q::Real, [1.0, 0.0, 1000.0]),
        number("years", "f_ana_ageing_years", Q::Real, [10.0, 0.01, 50.0]),
        part("wanted", "f_ana_ageing_wanted", 0.8),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[TableForm {
        id: "years",
        name: "f_ana_ageing_table",
        columns: &[
            ("ana_col_ageing_years", Q::Real),
            ("ana_col_ageing_left", Q::Real),
            ("ana_col_ageing_rest", Q::Real),
            ("ana_col_ageing_use", Q::Real),
        ],
        of_steps: false,
    }],
    charts: &[over(
        "left",
        "f_ana_ageing_chart",
        ("ana_axis_ageing_years", Q::Real),
        ("ana_axis_ageing_left", Q::Real),
    )],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("left", "ana_ageing_left", "Capacity Left", Q::Real),
        told("years", "ana_ageing_lasts", "Years to the Limit", Q::Real),
        told("at_rest", "ana_ageing_at_rest", "Lost at Rest", Q::Real),
        told("in_use", "ana_ageing_in_use", "Lost in Use", Q::Real),
    ],
    fields: &[],
    step: None,
};
