// SPDX-License-Identifier: AGPL-3.0-or-later
//! Splashing study: a liquid with a free surface that is poured, sloshes or
//! is thrown about by parts that move
//! (docs/design/grains-and-free-surfaces.md).

use super::particles::{count, number, GATE_LOAD, LONGEST, MOVING_LOAD, OUTLET_LOAD, START, STOP};
use super::{always, ChartForm, FieldForm, FieldId, LoadForm, Moves, Setting, StudyForm, Symbol};
use super::{TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, Load, SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property};

const ID: &str = "splashing";
/// The names of its own loads in files.
pub const LIQUID_INFLOW: &str = "liquid_inflow";
pub const LIQUID_FILL: &str = "liquid_fill";

static INFLOW: LoadForm = LoadForm {
    id: LIQUID_INFLOW,
    base: "Liquid Inflow",
    command: "ana_liquid_inflow",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "speed",
            "f_ana_liquid_inflow_speed",
            Q::Velocity,
            [1000.0, 0.0, 1e5],
        ),
        START,
        STOP,
    ],
    idle_without: &["speed"],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_splash_case",
};

static FILL: LoadForm = LoadForm {
    id: LIQUID_FILL,
    base: "Liquid Fill",
    command: "ana_liquid_fill",
    faces: FacesNeeded::Some,
    settings: &[number(
        "height",
        "f_ana_fill_height",
        Q::Real,
        [50.0, 0.1, 100.0],
    )],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_splash_case",
};

/// On the liquid; the walls have none.
pub static LIQUID_SPEED: FieldForm = FieldForm {
    id: "liquid_speed",
    name: "ana_liquid_speed",
    quantity: Q::Velocity,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};
pub static LIQUID_PRESSURE: FieldForm = FieldForm {
    id: "liquid_pressure",
    name: "ana_liquid_pressure",
    quantity: Q::Pressure,
    is_size: false,
    is_directed: false,
    small_is_bad: false,
};
const fn push(id: &'static str, name: &'static str) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity: Q::Pressure,
        is_size: true,
        is_directed: true,
        small_is_bad: false,
    }
}
/// On the walls; the liquid has none. The push by area, with its direction.
pub static SPLASH_PUSH: FieldForm = push("splash_push", "ana_splash_push");
pub static SPLASH_HARDEST: FieldForm = push("splash_hardest", "ana_splash_hardest");

fn brings_liquid(l: &Load) -> bool {
    l.is_form(LIQUID_INFLOW) || l.is_form(LIQUID_FILL)
}

pub static SPLASHING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Splashing",
        family: Family::Flow,
        question: "map_ask_splashing",
        command: "ana_case_splashing",
        prompt: "prompt_ana_case_splashing",
        basis: Basis::Own,
        needing: |_| Some(Needs::reading(&[Property::Density])),
        loads: Some(|l| matches!(l, Load::Acceleration(_))),
        needs_load: Some((brings_liquid, "ana_missing_liquid")),
        gives: &GIVES,
        shows: Shows::Form(ID),
        over_time: true,
        sensors: &[
            SensorKind::Form(Watched::new(ID, "hardest_push")),
            SensorKind::Form(Watched::new(ID, "highest")),
            SensorKind::Form(Watched::new(ID, "largest_force")),
            SensorKind::Form(Watched::new(ID, "torque")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        number(
            "density",
            "f_ana_liquid_density",
            Q::Density,
            [1000.0, 1.0, 25_000.0],
        ),
        number(
            "viscosity",
            "f_ana_liquid_viscosity",
            Q::Real,
            [1.0, 0.0, 1e7],
        ),
        Setting {
            id: "sticks",
            key: "f_ana_liquid_sticks",
            takes: Takes::Switch(false),
            when: always,
        },
        number("size", "f_ana_parcel_size", Q::Length, [5.0, 1e-3, 1e4]),
        number(
            "time",
            "f_ana_particles_time",
            Q::Time,
            [2.0, 1e-6, LONGEST],
        ),
        number(
            "measured",
            "f_ana_particles_measured",
            Q::Time,
            [0.0, 0.0, LONGEST],
        ),
        count("pictures", "f_ana_particles_pictures", [60, 2, 1000]),
        number("tile", "f_ana_particles_tile", Q::Length, [0.0, 0.0, 1e4]),
        number(
            "fastest",
            "f_ana_liquid_fastest",
            Q::Velocity,
            [0.0, 0.0, 1e6],
        ),
        number("calming", "f_ana_liquid_calming", Q::Real, [0.02, 0.0, 0.5]),
        count("most", "f_ana_parcel_most", [500_000, 1, 10_000_000]),
    ],
    list: None,
    joints: false,
    loads: &[&INFLOW, &FILL, &OUTLET_LOAD, &MOVING_LOAD, &GATE_LOAD],
    fields: &[
        &LIQUID_SPEED,
        &LIQUID_PRESSURE,
        &SPLASH_PUSH,
        &SPLASH_HARDEST,
    ],
    tables: &[TableForm {
        id: "parts",
        name: "f_ana_particles_parts",
        columns: &[
            ("ana_rep_name", Q::Real),
            ("ana_col_push_x", Q::Force),
            ("ana_col_push_y", Q::Force),
            ("ana_col_push_z", Q::Force),
            ("ana_col_push_most", Q::Pressure),
            ("ana_col_drive_torque", Q::Moment),
        ],
        of_steps: false,
    }],
    charts: &[
        ChartForm {
            id: "height",
            name: "f_ana_liquid_height_chart",
            x: ("ana_axis_particles_time", Q::Time),
            y: ("ana_axis_height", Q::Length),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "force",
            name: "f_ana_particles_force_chart",
            x: ("ana_axis_particles_time", Q::Time),
            y: ("ana_axis_push", Q::Force),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "mass",
            name: "f_ana_liquid_mass_chart",
            x: ("ana_axis_particles_time", Q::Time),
            y: ("ana_axis_mass", Q::Mass),
            logarithmic: [false, false],
        },
    ],
    moves: Moves::TrueSize,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("highest", "ana_liquid_highest", "Highest Splash", Q::Length),
        told("fastest", "ana_liquid_fastest", "Fastest Flow", Q::Velocity),
        told(
            "hardest_push",
            "ana_splash_hardest",
            "Hardest Push",
            Q::Pressure,
        ),
        told(
            "largest_force",
            "ana_largest_push",
            "Largest Force",
            Q::Force,
        ),
        told("torque", "ana_drive_torque", "Driving Torque", Q::Moment),
        told("inside", "ana_liquid_inside", "Mass Inside", Q::Mass),
        told("flow", "ana_liquid_flow", "Mass Flow", Q::Real),
        told("squeezed", "ana_liquid_squeezed", "Squeezed", Q::Real),
    ],
    fields: &[
        Shown::Form(FieldId(&LIQUID_SPEED)),
        Shown::Form(FieldId(&LIQUID_PRESSURE)),
        Shown::Form(FieldId(&SPLASH_PUSH)),
        Shown::Form(FieldId(&SPLASH_HARDEST)),
    ],
    step: Some(("ana_axis_particles_time", Q::Time)),
};
