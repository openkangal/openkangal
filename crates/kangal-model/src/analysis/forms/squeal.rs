// SPDX-License-Identifier: AGPL-3.0-or-later
//! Squeal study: bodies pressed on one that turns, and the friction between them at
//! which a motion feeds itself (docs/design/response-by-modes.md, "Squeal").

use super::turning_axis::{AT_X, AT_Y, AT_Z, AXIS};
use super::{always, ChartForm, LoadForm, Moves, Setting, Settings, StudyForm, TableForm, Takes};
use super::{Symbol, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Family, Held, Kind, Shows};
use crate::analysis::{FacesNeeded, Load, Restraint, SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "squeal";
const TURNING_ID: &str = "squeal_turning";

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

const fn count(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

fn several(s: &Settings) -> bool {
    s.count("steps") > 1
}

/// The body that turns under the others.
static TURNING: LoadForm = LoadForm {
    id: TURNING_ID,
    base: "Turning Body",
    command: "ana_squeal_turning",
    faces: FacesNeeded::Some,
    settings: &[
        AXIS,
        AT_X,
        AT_Y,
        AT_Z,
        number(
            "speed",
            "f_ana_squeal_speed",
            Q::AngularVelocity,
            [30.0, -1e6, 1e6],
        ),
    ],
    idle_without: &["speed"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_squeal_study",
};

pub static SQUEAL: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Squeal",
        family: Family::Vibration,
        question: "map_ask_squeal",
        command: "ana_case_squeal",
        prompt: "prompt_ana_case_squeal",
        held: Held::Must,
        restraints: Restraint::holds_both_ways,
        // The turning is that of the turning body alone.
        loads: Some(|l| {
            l.is_of_structure() && !matches!(l, Load::Rotation { .. } | Load::Temperature(_))
        }),
        needs_load: Some((|l| l.is_form(TURNING_ID), "ana_missing_squeal_turning")),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |_| Some(Needs::of(Needing::Frequency)),
        joints_open: true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "limit")),
            SensorKind::Form(Watched::new(ID, "frequency")),
            SensorKind::Form(Watched::new(ID, "growth")),
        ],
        first_sensors: 2,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        count("steps", "f_ana_squeal_steps", [6, 1, 40]),
        Setting {
            when: several,
            ..number("from", "f_ana_squeal_from", Q::Real, [0.1, 0.0, 3.0])
        },
        number("to", "f_ana_squeal_to", Q::Real, [0.6, 0.0, 3.0]),
        Setting {
            when: several,
            ..count("narrowed", "f_ana_squeal_narrowed", [3, 0, 10])
        },
        // For each m/s.
        number("falls", "f_ana_squeal_falls", Q::Real, [0.0, 0.0, 100.0]),
        // Percent.
        number("damping", "f_ana_squeal_damping", Q::Real, [0.0, 0.0, 50.0]),
        number(
            "highest",
            "f_ana_squeal_highest",
            Q::Frequency,
            [10_000.0, 1.0, 1e6],
        ),
        count("motions", "f_ana_squeal_motions", [20, 1, 200]),
    ],
    list: None,
    joints: false,
    loads: &[&TURNING],
    fields: &[],
    tables: &[
        TableForm {
            id: "pictures",
            name: "f_ana_squeal_pictures",
            columns: &[
                ("ana_col_squeal_shown", Q::Real),
                ("ana_col_squeal_friction", Q::Real),
                ("ana_col_squeal_frequency", Q::Frequency),
                ("ana_col_squeal_growth", Q::Real),
            ],
            of_steps: true,
        },
        TableForm {
            id: "frictions",
            name: "f_ana_squeal_frictions",
            columns: &[
                ("ana_col_squeal_friction", Q::Real),
                ("ana_col_squeal_growing", Q::Real),
                ("ana_col_squeal_frequency", Q::Frequency),
                ("ana_col_squeal_growth", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "faces",
            name: "f_ana_squeal_faces",
            columns: &[
                ("ana_col_squeal_joint", Q::Real),
                ("ana_col_squeal_push", Q::Force),
                ("ana_col_squeal_area", Q::Area),
                ("ana_col_squeal_pressure", Q::Pressure),
            ],
            of_steps: false,
        },
    ],
    charts: &[ChartForm {
        id: "growth",
        name: "f_ana_squeal_chart",
        x: ("ana_axis_squeal_friction", Q::Real),
        y: ("ana_axis_squeal_growth", Q::Real),
        logarithmic: [false; 2],
    }],
    moves: Moves::Swinging,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
        told(
            "limit",
            "ana_squeal_limit",
            "Friction That Squeals",
            Q::Real,
        ),
        told(
            "quiet",
            "ana_squeal_quiet",
            "Friction Without Squeal",
            Q::Real,
        ),
        told(
            "frequency",
            "ana_squeal_frequency",
            "Frequency of the Squeal",
            Q::Frequency,
        ),
        // Percent of the critical damping.
        told(
            "growth",
            "ana_squeal_growth",
            "Growth of the Squeal",
            Q::Real,
        ),
        told(
            "pressure",
            "ana_squeal_pressure",
            "Largest Pressure on the Faces",
            Q::Pressure,
        ),
    ],
    fields: &[Shown::Displacement, Shown::ContactPressure],
    step: Some(("ana_mode", Q::Frequency)),
};
