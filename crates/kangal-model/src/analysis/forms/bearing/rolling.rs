// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rolling Bearing study: a row of balls or rollers under load at speed.

use super::super::crack_growth::{length, number};
use super::super::{ChartForm, Moves, Settings, StudyForm, TableForm, Watched};
use super::{
    asked, choice, count, BEARING, BEARING_SUPPORT, DAMPING_OVER_SPEED, FASTEST, HEAT_OVER_SPEED,
    LIFE_FACTORS, STIFFNESS_OVER_SPEED, TABLE_OF_SPEEDS,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "rolling_bearing";

fn has_balls(s: &Settings) -> bool {
    s.chosen("rolls") == "balls"
}

fn has_rollers(s: &Settings) -> bool {
    !has_balls(s)
}

fn has_cones(s: &Settings) -> bool {
    s.chosen("rolls") == "cones"
}

/// Do they carry along the axis?
fn holds_along(s: &Settings) -> bool {
    s.chosen("rolls") != "rollers"
}

/// Is there room between balls and races before the load comes?
fn has_clearance(s: &Settings) -> bool {
    s.chosen("rolls") == "rollers" || has_balls(s) && s.get("angle") == 0.0
}

fn is_preloaded(s: &Settings) -> bool {
    holds_along(s) && s.get("preload") > 0.0
}

const fn over_speed(id: &'static str, name: &'static str, y: (&'static str, Q)) -> ChartForm {
    ChartForm {
        id,
        name,
        x: ("ana_axis_bearing_speed", Q::AngularVelocity),
        y,
        logarithmic: [false, false],
    }
}

pub static ROLLING_BEARING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Rolling Bearing",
        question: "map_ask_rolling",
        command: "ana_case_rolling",
        prompt: "prompt_ana_case_rolling",
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "stiffness")),
            SensorKind::Form(Watched::new(ID, "life")),
            SensorKind::Form(Watched::new(ID, "pressure")),
            SensorKind::Form(Watched::new(ID, "heat")),
        ],
        first_sensors: 3,
        ..BEARING
    },
    settings: &[
        choice(
            "rolls",
            "f_ana_bearing_rolls",
            &["balls", "rollers", "cones"],
            &["ana_rolls_balls", "ana_rolls_rollers", "ana_rolls_cones"],
        ),
        length("element", "f_ana_bearing_element", 7.938),
        length("circle", "f_ana_bearing_circle", 33.5),
        count("count", "f_ana_bearing_count", [8, 3, 500]),
        asked(
            number("angle", "f_ana_bearing_angle", Q::Angle, [0.0, 0.0, 1.4]),
            has_balls,
        ),
        asked(
            number(
                "inner_groove",
                "f_ana_bearing_inner_groove",
                Q::Real,
                [0.52, 0.501, 1.0],
            ),
            has_balls,
        ),
        asked(
            number(
                "outer_groove",
                "f_ana_bearing_outer_groove",
                Q::Real,
                [0.52, 0.501, 1.0],
            ),
            has_balls,
        ),
        asked(length("length", "f_ana_bearing_length", 8.0), has_rollers),
        asked(
            number(
                "cone_outer",
                "f_ana_bearing_cone_outer",
                Q::Angle,
                [0.25, 1e-3, 1.2],
            ),
            has_cones,
        ),
        asked(
            number(
                "cone_inner",
                "f_ana_bearing_cone_inner",
                Q::Angle,
                [0.2, 1e-3, 1.2],
            ),
            has_cones,
        ),
        asked(
            number(
                "cone_rib",
                "f_ana_bearing_cone_rib",
                Q::Angle,
                [0.18, 0.0, 1.2],
            ),
            has_cones,
        ),
        asked(
            number("crown", "f_ana_bearing_crown", Q::Length, [0.0, 0.0, 1.0]),
            has_rollers,
        ),
        number("tilt", "f_ana_bearing_tilt", Q::Angle, [0.0, -0.05, 0.05]),
        asked(
            number(
                "clearance",
                "f_ana_bearing_clearance",
                Q::Length,
                [0.01, -1.0, 10.0],
            ),
            has_clearance,
        ),
        choice(
            "made_of",
            "f_ana_bearing_made_of",
            &["steel", "ceramic"],
            &["ana_balls_steel", "ana_balls_ceramic"],
        ),
        number(
            "radial",
            "f_ana_bearing_radial",
            Q::Force,
            [500.0, 0.0, 1e9],
        ),
        asked(
            number("axial", "f_ana_bearing_axial", Q::Force, [0.0, 0.0, 1e9]),
            holds_along,
        ),
        asked(
            number(
                "preload",
                "f_ana_bearing_preload",
                Q::Force,
                [0.0, 0.0, 1e9],
            ),
            holds_along,
        ),
        asked(
            choice(
                "preload_by",
                "f_ana_bearing_preload_by",
                &["springs", "nut"],
                &["ana_preload_springs", "ana_preload_nut"],
            ),
            is_preloaded,
        ),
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
        number(
            "viscosity",
            "f_ana_bearing_viscosity",
            Q::Real,
            [12.0, 1e-3, 1e6],
        ),
        choice(
            "oil",
            "f_ana_bearing_oil",
            &["little", "bath"],
            &["ana_oil_little", "ana_oil_bath"],
        ),
        number("rating", "f_ana_bearing_rating", Q::Force, [0.0, 0.0, 1e9]),
    ],
    list: None,
    joints: false,
    loads: &[&BEARING_SUPPORT, &LIFE_FACTORS],
    fields: &[],
    tables: &[
        TableForm {
            id: "balls",
            name: "f_ana_bearing_balls",
            columns: &[
                ("ana_col_ball_around", Q::Angle),
                ("ana_col_ball_inner_force", Q::Force),
                ("ana_col_ball_outer_force", Q::Force),
                ("ana_col_ball_inner_angle", Q::Angle),
                ("ana_col_ball_outer_angle", Q::Angle),
                ("ana_col_ball_inner_pressure", Q::Pressure),
                ("ana_col_ball_outer_pressure", Q::Pressure),
                ("ana_col_ball_rib", Q::Force),
            ],
            of_steps: false,
        },
        TABLE_OF_SPEEDS,
    ],
    charts: &[
        STIFFNESS_OVER_SPEED,
        ChartForm {
            id: "stiffness_of_load",
            name: "f_ana_bearing_load_chart",
            x: ("ana_axis_bearing_load", Q::Real),
            y: ("ana_col_bearing_stiffness", Q::Real),
            logarithmic: [false, false],
        },
        over_speed(
            "forces",
            "f_ana_bearing_force_chart",
            ("ana_col_ball_force", Q::Force),
        ),
        over_speed(
            "pressures",
            "f_ana_bearing_pressure_chart",
            ("ana_col_ball_pressure", Q::Pressure),
        ),
        over_speed(
            "angles",
            "f_ana_bearing_angle_chart",
            ("ana_col_ball_angle", Q::Angle),
        ),
        ChartForm {
            logarithmic: [false, true],
            ..over_speed(
                "lives",
                "f_ana_bearing_life_chart",
                ("ana_col_bearing_life", Q::Real),
            )
        },
        HEAT_OVER_SPEED,
        DAMPING_OVER_SPEED,
    ],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    numbers: &[
        told(
            "stiffness",
            "ana_bearing_radial_stiffness",
            "Radial Stiffness",
            Q::Real,
        ),
        told(
            "axial_stiffness",
            "ana_bearing_axial_stiffness",
            "Axial Stiffness",
            Q::Real,
        ),
        told("life", "ana_bearing_life_hours", "Bearing Life", Q::Real),
        told(
            "modified_life",
            "ana_bearing_modified_life",
            "Modified Life",
            Q::Real,
        ),
        told(
            "pressure",
            "ana_bearing_pressure",
            "Largest Ball Pressure",
            Q::Pressure,
        ),
        told(
            "force",
            "ana_bearing_ball_force",
            "Largest Ball Force",
            Q::Force,
        ),
        told("heat", "ana_bearing_heat", "Bearing Heat", Q::Power),
        told("moment", "ana_bearing_moment", "Friction", Q::Moment),
        told(
            "tilting",
            "ana_bearing_tilting",
            "Moment of the Tilt",
            Q::Moment,
        ),
        told("moved", "ana_bearing_moved", "Radial Give", Q::Length),
        told(
            "axial_moved",
            "ana_bearing_axial_moved",
            "Axial Give",
            Q::Length,
        ),
        told(
            "held_force",
            "ana_bearing_held_force",
            "Axial Force",
            Q::Force,
        ),
        told(
            "dynamic",
            "ana_bearing_dynamic",
            "Dynamic Load Rating",
            Q::Force,
        ),
        told(
            "at_rest",
            "ana_bearing_at_rest",
            "Static Load Rating",
            Q::Force,
        ),
        told(
            "speed_value",
            "ana_bearing_speed_value",
            "Speed Value",
            Q::Real,
        ),
    ],
    fields: &[],
    step: None,
};
