// SPDX-License-Identifier: AGPL-3.0-or-later
//! Floating study: how deep and how level a craft lies in the water, what turns it back when it
//! heels, and how still water bends it (docs/design/floating.md).

use super::room::{choice, number};
use super::{
    always, ChartForm, FieldForm, FieldId, LoadForm, Moves, Setting, Settings, StudyForm, Symbol,
    TableForm, Takes, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use crate::units::Quantity as Q;
use std::f64::consts::PI;

const ID: &str = "floating";
const DEGREE: f64 = PI / 180.0;
/// mm.
const FAR: f64 = 1e7;

/// How deep a place lies under water, mm; below 0 it is over it.
pub static FLOAT_DEPTH: FieldForm = FieldForm {
    id: "float_depth",
    name: "ana_field_float_depth",
    quantity: Q::Length,
    is_size: false,
    is_directed: false,
    small_is_bad: false,
};

fn is_tank(s: &Settings) -> bool {
    s.chosen("is") == "tank"
}

/// A body that is no part of the hull.
pub static FLOAT_BODY: LoadForm = LoadForm {
    id: "float_body",
    base: "Body Aboard",
    command: "ana_float_body",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "is",
            "f_ana_float_is",
            &["cargo", "tank", "room"],
            &["ana_float_cargo", "ana_float_tank", "ana_float_room"],
        ),
        Setting {
            when: is_tank,
            // Percent of its room.
            ..number("filled", "f_ana_float_filled", Q::Real, [50.0, 0.0, 100.0])
        },
        Setting {
            when: is_tank,
            ..number(
                "density",
                "f_ana_float_liquid",
                Q::Density,
                [1000.0, 0.0, 25_000.0],
            )
        },
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_floating",
};

/// A mass at a place that is not drawn.
pub static FLOAT_WEIGHT: LoadForm = LoadForm {
    id: "float_weight",
    base: "Weight Aboard",
    command: "ana_float_weight",
    faces: FacesNeeded::None,
    settings: &[
        number("mass", "f_ana_float_mass", Q::Mass, [75.0, 0.0, 1e12]),
        number("x", "f_ana_float_x", Q::Length, [0.0, -FAR, FAR]),
        number("y", "f_ana_float_y", Q::Length, [0.0, -FAR, FAR]),
        number("z", "f_ana_float_z", Q::Length, [0.0, -FAR, FAR]),
    ],
    idle_without: &["mass"],
    symbol: Symbol::None,
    no_study: "err_ana_no_floating",
};

/// Where water would come in.
pub static FLOAT_OPENING: LoadForm = LoadForm {
    id: "float_opening",
    base: "Place To Keep Dry",
    command: "ana_float_opening",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_floating",
};

fn is_typed(s: &Settings) -> bool {
    s.chosen("weighs") == "typed"
}

const fn typed(id: &'static str, key: &'static str) -> Setting {
    Setting {
        when: is_typed,
        ..number(id, key, Q::Length, [0.0, -FAR, FAR])
    }
}

pub static FLOATING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Floating",
        family: Family::Structure,
        question: "map_ask_floating",
        command: "ana_case_floating",
        prompt: "prompt_ana_case_floating",
        basis: Basis::Own,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "draught")),
            SensorKind::Form(Watched::new(ID, "holds")),
            SensorKind::Form(Watched::new(ID, "gone")),
            SensorKind::Form(Watched::new(ID, "heel")),
        ],
        first_sensors: 3,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        number(
            "water",
            "f_ana_float_water",
            Q::Density,
            [1025.0, 1.0, 25_000.0],
        ),
        choice(
            "up",
            "f_ana_float_up",
            &["z", "y", "x"],
            &["ana_float_up_z", "ana_float_up_y", "ana_float_up_x"],
        ),
        choice(
            "along",
            "f_ana_float_along",
            &["longer", "shorter"],
            &["ana_float_longer", "ana_float_shorter"],
        ),
        choice(
            "weighs",
            "f_ana_float_weighs",
            &["bodies", "typed"],
            &["ana_float_by_bodies", "ana_float_by_typed"],
        ),
        Setting {
            when: is_typed,
            ..number(
                "mass",
                "f_ana_float_own_mass",
                Q::Mass,
                [1000.0, 1e-9, 1e12],
            )
        },
        typed("x", "f_ana_float_own_x"),
        typed("y", "f_ana_float_own_y"),
        typed("z", "f_ana_float_own_z"),
        number(
            "most",
            "f_ana_float_most",
            Q::Angle,
            [90.0 * DEGREE, 5.0 * DEGREE, 180.0 * DEGREE],
        ),
        number(
            "step",
            "f_ana_float_step",
            Q::Angle,
            [2.0 * DEGREE, 0.25 * DEGREE, 15.0 * DEGREE],
        ),
        number(
            "area_to",
            "f_ana_float_area_to",
            Q::Angle,
            [40.0 * DEGREE, 1.0 * DEGREE, 180.0 * DEGREE],
        ),
        Setting {
            id: "trims",
            key: "f_ana_float_trims",
            takes: Takes::Switch(true),
            when: always,
        },
    ],
    list: None,
    joints: false,
    loads: &[&FLOAT_BODY, &FLOAT_OPENING, &FLOAT_WEIGHT],
    fields: &[&FLOAT_DEPTH],
    tables: &[
        TableForm {
            id: "arms",
            name: "f_ana_float_arms",
            columns: &[
                ("ana_col_float_heel", Q::Angle),
                ("ana_col_float_arm", Q::Length),
                ("ana_col_float_trim", Q::Angle),
            ],
            of_steps: false,
        },
        TableForm {
            id: "weights",
            name: "f_ana_float_weights",
            columns: &[
                ("ana_rep_name", Q::Real),
                ("ana_mass", Q::Mass),
                ("ana_col_float_x", Q::Length),
                ("ana_col_float_y", Q::Length),
                ("ana_col_float_z", Q::Length),
            ],
            of_steps: false,
        },
        TableForm {
            id: "dry",
            name: "f_ana_float_dry",
            columns: &[
                ("ana_rep_name", Q::Real),
                ("ana_col_float_over", Q::Length),
                ("ana_col_float_under_at", Q::Angle),
            ],
            of_steps: false,
        },
        TableForm {
            id: "tanks",
            name: "f_ana_float_tanks",
            columns: &[
                ("ana_rep_name", Q::Real),
                ("ana_col_float_filled", Q::Real),
                ("ana_col_float_lost", Q::Length),
                ("ana_col_float_worst", Q::Real),
                ("ana_col_float_then", Q::Length),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "arm",
            name: "f_ana_float_curve",
            x: ("ana_col_float_heel", Q::Angle),
            y: ("ana_col_float_arm", Q::Length),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "shear",
            name: "f_ana_float_shear",
            x: ("ana_axis_float_along", Q::Length),
            y: ("ana_axis_float_shear", Q::Force),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "moment",
            name: "f_ana_float_moment",
            x: ("ana_axis_float_along", Q::Length),
            y: ("ana_axis_float_moment", Q::Moment),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::TrueSize,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("draught", "ana_float_draught", "Draught", Q::Length),
        told("heel", "ana_float_heel", "Heel", Q::Angle),
        told("trim", "ana_float_trim", "Trim", Q::Angle),
        told("mass", "ana_mass", "Mass", Q::Mass),
        told(
            "holds",
            "ana_float_holds",
            "Metacentric Height Across",
            Q::Length,
        ),
        told(
            "holds_along",
            "ana_float_holds_along",
            "Metacentric Height Along",
            Q::Length,
        ),
        told("largest", "ana_float_largest", "Largest Arm", Q::Length),
        told(
            "largest_at",
            "ana_float_largest_at",
            "Heel Of The Largest Arm",
            Q::Angle,
        ),
        told("gone", "ana_float_gone", "Heel Without An Arm", Q::Angle),
        // m rad.
        told("area", "ana_float_area", "Area Below The Arm", Q::Real),
        told(
            "wet_at",
            "ana_float_wet_at",
            "Heel That Lets Water In",
            Q::Angle,
        ),
        told("shear", "ana_float_most_shear", "Largest Shear", Q::Force),
        told(
            "moment",
            "ana_float_most_moment",
            "Largest Moment",
            Q::Moment,
        ),
    ],
    fields: &[Shown::Form(FieldId(&FLOAT_DEPTH))],
    step: None,
};
