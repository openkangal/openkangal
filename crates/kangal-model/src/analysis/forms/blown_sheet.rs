// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blown Sheet study: how thin a hot sheet gets in a mould, and what pressure a
//! balloon of rubber takes, by formula. Numbers alone: no body.

use super::{
    always, ChartForm, Moves, Setting, Settings, StudyForm, TableForm, Takes, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "blown_sheet";
const DEGREE: f64 = std::f64::consts::PI / 180.0;

const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
    when: fn(&Settings) -> bool,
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
        when,
    }
}

fn cone(s: &Settings) -> bool {
    s.chosen("into") == "cone"
}
fn trough(s: &Settings) -> bool {
    s.chosen("into") == "trough"
}
fn balloon(s: &Settings) -> bool {
    s.chosen("into") == "balloon"
}

pub static BLOWN_SHEET: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Blown Sheet",
        family: Family::Shape,
        question: "map_ask_blown_sheet",
        command: "ana_case_blown_sheet",
        prompt: "prompt_ana_case_blown_sheet",
        basis: Basis::Numbers,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "thinnest")),
            SensorKind::Form(Watched::new(ID, "pressure")),
        ],
        first_sensors: 1,
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "into",
            key: "f_ana_blown_into",
            takes: Takes::Choice {
                ids: &["cone", "trough", "balloon"],
                keys: &["ana_blown_cone", "ana_blown_trough", "ana_blown_balloon"],
                usual: 0,
            },
            when: always,
        },
        number(
            "thick",
            "f_ana_blown_thick",
            Q::Length,
            [1.0, 1e-4, 1e3],
            always,
        ),
        number(
            "half",
            "f_ana_blown_half",
            Q::Angle,
            [30.0 * DEGREE, 2.0 * DEGREE, 88.0 * DEGREE],
            cone,
        ),
        number(
            "mouth",
            "f_ana_blown_mouth",
            Q::Length,
            [100.0, 1e-2, 1e5],
            cone,
        ),
        number("tip", "f_ana_blown_tip", Q::Length, [10.0, 1e-3, 1e5], cone),
        number(
            "wide",
            "f_ana_blown_wide",
            Q::Length,
            [100.0, 1e-2, 1e5],
            trough,
        ),
        number(
            "deep",
            "f_ana_blown_deep",
            Q::Length,
            [75.0, 1e-2, 1e5],
            trough,
        ),
        number(
            "corner",
            "f_ana_blown_corner",
            Q::Length,
            [5.0, 1e-3, 1e5],
            trough,
        ),
        number(
            "radius",
            "f_ana_blown_radius",
            Q::Length,
            [50.0, 1e-2, 1e5],
            balloon,
        ),
        number(
            "first",
            "f_ana_blown_first",
            Q::Pressure,
            [0.2, 1e-9, 1e4],
            balloon,
        ),
        number(
            "second",
            "f_ana_blown_second",
            Q::Pressure,
            [0.02, 0.0, 1e4],
            balloon,
        ),
        number(
            "stretch",
            "f_ana_blown_stretch",
            Q::Real,
            [2.0, 1.001, 8.0],
            balloon,
        ),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[TableForm {
        id: "wall",
        name: "f_ana_blown_rest",
        columns: &[
            ("ana_col_blown_place", Q::Real),
            ("ana_col_blown_at", Q::Length),
            ("ana_col_blown_thick", Q::Length),
            // Percent.
            ("ana_col_blown_left", Q::Real),
        ],
        of_steps: false,
    }],
    charts: &[
        ChartForm {
            id: "along",
            name: "f_ana_blown_down_wall",
            x: ("ana_axis_blown_down", Q::Length),
            y: ("ana_axis_blown_thick", Q::Length),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "balloon",
            name: "f_ana_blown_pressure",
            x: ("ana_axis_blown_stretch", Q::Real),
            y: ("ana_axis_die_pressure", Q::Pressure),
            logarithmic: [false, false],
        },
    ],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    numbers: &[
        told(
            "thinnest",
            "ana_blown_thinnest",
            "Thinnest Place",
            Q::Length,
        ),
        told("left", "ana_blown_left", "Left of the Sheet, %", Q::Real),
        told(
            "pressure",
            "ana_blown_pressure",
            "Pressure Inside",
            Q::Pressure,
        ),
        told(
            "stress",
            "ana_blown_stress",
            "Pull in the Skin",
            Q::Pressure,
        ),
        told(
            "highest",
            "ana_blown_highest",
            "Highest Pressure",
            Q::Pressure,
        ),
        told(
            "highest_at",
            "ana_blown_highest_at",
            "Stretch of the Highest Pressure",
            Q::Real,
        ),
    ],
    fields: &[],
    step: None,
};
