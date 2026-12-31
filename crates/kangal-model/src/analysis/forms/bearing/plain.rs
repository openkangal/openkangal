// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plain Bearing study: a shaft afloat on its oil film.

use super::super::crack_growth::{length, number};
use super::super::{ChartForm, Moves, Settings, StudyForm, Watched};
use super::{
    asked, choice, count, BEARING, BEARING_SUPPORT, DAMPING_OVER_SPEED, FASTEST, HEAT_OVER_SPEED,
    STIFFNESS_OVER_SPEED, TABLE_OF_SPEEDS,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "plain_bearing";

fn by_film(s: &Settings) -> bool {
    s.chosen("by") == "film"
}

fn has_lobes(s: &Settings) -> bool {
    by_film(s) && s.chosen("outline") != "round"
}

fn is_round(s: &Settings) -> bool {
    by_film(s) && !has_lobes(s)
}

/// Does the oil come in at a place that is typed?
fn is_placed(s: &Settings) -> bool {
    is_round(s) && matches!(s.chosen("inlet"), "one" | "two")
}

/// By lines along the shaft?
fn has_lines(s: &Settings) -> bool {
    has_lobes(s) || is_round(s) && s.chosen("inlet") != "ring"
}

fn warms(s: &Settings) -> bool {
    by_film(s) && s.chosen("oil") == "warms"
}

fn is_typed(s: &Settings) -> bool {
    !warms(s)
}

pub static PLAIN_BEARING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Plain Bearing",
        question: "map_ask_plain_bearing",
        command: "ana_case_plain_bearing",
        prompt: "prompt_ana_case_plain_bearing",
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "thinnest")),
            SensorKind::Form(Watched::new(ID, "warmer")),
            SensorKind::Form(Watched::new(ID, "heat")),
        ],
        first_sensors: 3,
        ..BEARING
    },
    settings: &[
        length("diameter", "f_ana_plain_diameter", 20.0),
        length("width", "f_ana_plain_width", 10.0),
        length("gap", "f_ana_plain_gap", 0.02),
        choice(
            "by",
            "f_ana_plain_by",
            &["film", "short"],
            &["ana_plain_by_film", "ana_plain_by_short"],
        ),
        asked(
            choice(
                "outline",
                "f_ana_plain_outline",
                &["round", "two", "three", "four"],
                &[
                    "ana_plain_round",
                    "ana_plain_two_lobes",
                    "ana_plain_three_lobes",
                    "ana_plain_four_lobes",
                ],
            ),
            by_film,
        ),
        asked(
            number("preload", "f_ana_plain_preload", Q::Real, [0.5, 0.0, 0.9]),
            has_lobes,
        ),
        asked(
            number("lobe_at", "f_ana_plain_lobe_at", Q::Angle, [0.0, -7.0, 7.0]),
            has_lobes,
        ),
        asked(
            choice(
                "inlet",
                "f_ana_plain_inlet",
                &["widest", "one", "two", "ring"],
                &[
                    "ana_plain_inlet_widest",
                    "ana_plain_inlet_one",
                    "ana_plain_inlet_two",
                    "ana_plain_inlet_ring",
                ],
            ),
            is_round,
        ),
        asked(
            number(
                "inlet_at",
                "f_ana_plain_inlet_at",
                Q::Angle,
                [-std::f64::consts::FRAC_PI_2, -7.0, 7.0],
            ),
            is_placed,
        ),
        asked(
            number(
                "inlet_long",
                "f_ana_plain_inlet_long",
                Q::Real,
                [0.8, 0.01, 1.0],
            ),
            has_lines,
        ),
        asked(
            number(
                "inlet_pressure",
                "f_ana_plain_inlet_pressure",
                Q::Pressure,
                [0.0, 0.0, 1e3],
            ),
            by_film,
        ),
        asked(
            choice(
                "oil",
                "f_ana_plain_oil",
                &["typed", "warms"],
                &["ana_plain_oil_typed", "ana_plain_oil_warms"],
            ),
            by_film,
        ),
        asked(
            number(
                "viscosity",
                "f_ana_plain_viscosity",
                Q::Real,
                [15.0, 1e-4, 1e7],
            ),
            is_typed,
        ),
        asked(
            number(
                "oil_cold",
                "f_ana_plain_oil_cold",
                Q::Real,
                [46.0, 2.0, 1e5],
            ),
            warms,
        ),
        asked(
            number("oil_warm", "f_ana_plain_oil_warm", Q::Real, [6.8, 2.0, 1e4]),
            warms,
        ),
        asked(
            number(
                "enters",
                "f_ana_plain_enters",
                Q::Temperature,
                [313.15, 220.0, 570.0],
            ),
            warms,
        ),
        asked(
            number("taken", "f_ana_plain_taken", Q::Real, [1.0, 0.05, 1.0]),
            warms,
        ),
        number("load", "f_ana_plain_load", Q::Force, [100.0, 1e-6, 1e9]),
        number(
            "running",
            "f_ana_bearing_running",
            Q::AngularVelocity,
            [10_000.0, 1.0, FASTEST],
        ),
        number(
            "most",
            "f_ana_bearing_most",
            Q::AngularVelocity,
            [30_000.0, 1.0, FASTEST],
        ),
        count("steps", "f_ana_bearing_steps", [60, 2, 1000]),
        asked(
            choice(
                "places",
                "f_ana_plain_places",
                &["usual", "fine"],
                &["ana_plain_places_usual", "ana_plain_places_fine"],
            ),
            by_film,
        ),
    ],
    list: None,
    joints: false,
    loads: &[&BEARING_SUPPORT],
    fields: &[],
    tables: &[TABLE_OF_SPEEDS],
    charts: &[
        STIFFNESS_OVER_SPEED,
        DAMPING_OVER_SPEED,
        ChartForm {
            id: "pressure",
            name: "f_ana_plain_pressure_chart",
            x: ("ana_axis_plain_around", Q::Angle),
            y: ("ana_plain_pressure", Q::Pressure),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "thinnest",
            name: "f_ana_plain_film_chart",
            x: ("ana_axis_bearing_speed", Q::AngularVelocity),
            y: ("ana_col_plain_film", Q::Length),
            logarithmic: [false, false],
        },
        HEAT_OVER_SPEED,
    ],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("thinnest", "ana_plain_thinnest", "Thinnest Film", Q::Length),
        told("reach", "ana_plain_reach", "Eccentricity", Q::Real),
        told("behind", "ana_plain_behind", "Attitude Angle", Q::Angle),
        told("heat", "ana_bearing_heat", "Bearing Heat", Q::Power),
        told("moment", "ana_bearing_moment", "Friction", Q::Moment),
        told("flow", "ana_plain_flow", "Oil Flow", Q::Real),
        told(
            "warmer",
            "ana_plain_warmer",
            "Oil Warming",
            Q::TemperatureDifference,
        ),
        told(
            "pressure",
            "ana_plain_pressure",
            "Largest Film Pressure",
            Q::Pressure,
        ),
        told("film", "ana_plain_film", "Film Temperature", Q::Temperature),
        told(
            "viscosity",
            "ana_plain_film_viscosity",
            "Film Viscosity",
            Q::Real,
        ),
        told("reynolds", "ana_plain_reynolds", "Reynolds Number", Q::Real),
    ],
    fields: &[],
    step: None,
};
