// SPDX-License-Identifier: AGPL-3.0-or-later
//! Antenna on a Body study: what bodies of metal that are large against the
//! wave make of the waves of small antennas beside them, and the currents such
//! bodies have by themselves (docs/design/waves-on-bodies.md).

use super::super::{LoadForm, Symbol};
use super::{choice, count, field, number, HIGHEST, LOWEST, Q};
use crate::analysis::forms::{
    ChartForm, FieldForm, FieldId, Moves, Setting, Settings, StudyForm, TableForm, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "antenna_on_body";
/// mm.
const FAR: f64 = 1e7;

fn sends(s: &Settings) -> bool {
    s.chosen("find") == "sent"
}

/// An antenna far smaller than the wave, somewhere outside of the bodies.
pub static SMALL_ANTENNA: LoadForm = LoadForm {
    id: "small_antenna",
    base: "Small Antenna",
    command: "ana_small_antenna",
    faces: FacesNeeded::None,
    settings: &[
        number("x", "f_ana_antenna_x", Q::Length, [0.0, -FAR, FAR]),
        number("y", "f_ana_antenna_y", Q::Length, [0.0, -FAR, FAR]),
        number("z", "f_ana_antenna_z", Q::Length, [0.0, -FAR, FAR]),
        number(
            "along_x",
            "f_ana_antenna_along_x",
            Q::Real,
            [0.0, -1e6, 1e6],
        ),
        number(
            "along_y",
            "f_ana_antenna_along_y",
            Q::Real,
            [0.0, -1e6, 1e6],
        ),
        number(
            "along_z",
            "f_ana_antenna_along_z",
            Q::Real,
            [1.0, -1e6, 1e6],
        ),
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_antenna_on_body",
};

/// The largest one in a period.
pub static SKIN_CURRENT: FieldForm =
    field("skin_current", "ana_skin_current", Q::MagneticField, false);
/// At one moment.
pub static SKIN_CURRENT_NOW: FieldForm = field(
    "skin_current_now",
    "ana_skin_current_now",
    Q::MagneticField,
    true,
);
/// Of an own shape, the largest one 1.
pub static OWN_CURRENT: FieldForm = field("own_current", "ana_own_current", Q::Real, true);

pub static ANTENNA_ON_BODY: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Antenna on a Body",
        family: Family::Electric,
        question: "map_ask_antenna_on_body",
        command: "ana_case_antenna_on_body",
        prompt: "prompt_ana_case_antenna_on_body",
        basis: Basis::Own,
        // What is no metal is refused by the engine.
        has_values: |_| true,
        needing: |_| Some(Needs::of(Needing::Waves)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "directivity")),
            SensorKind::Form(Watched::new(ID, "over_alone")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        choice(
            "find",
            "f_ana_on_body_find",
            &["sent", "own"],
            &["ana_on_body_sent", "ana_on_body_own"],
        ),
        number(
            "frequency",
            "f_ana_on_body_frequency",
            Q::WaveFrequency,
            [1.0, LOWEST, HIGHEST],
        ),
        choice(
            "ground",
            "f_ana_on_body_ground",
            &["none", "x", "y", "z"],
            &[
                "ana_on_body_ground_none",
                "ana_on_body_ground_x",
                "ana_on_body_ground_y",
                "ana_on_body_ground_z",
            ],
        ),
        Setting {
            when: |s| s.chosen("ground") != "none",
            ..number(
                "ground_at",
                "f_ana_on_body_ground_at",
                Q::Length,
                [0.0, -FAR, FAR],
            )
        },
        Setting {
            when: sends,
            ..number("power", "f_ana_on_body_power", Q::Power, [1.0, 1e-9, 1e9])
        },
        Setting {
            when: sends,
            ..number(
                "phase",
                "f_ana_wave_phase",
                Q::Angle,
                [0.0, -std::f64::consts::TAU, std::f64::consts::TAU],
            )
        },
        count("shapes", "f_ana_on_body_shapes", [10, 1, 40], |s| !sends(s)),
        number(
            "elements",
            "f_ana_on_body_elements",
            Q::Length,
            [0.0, 0.0, 1e6],
        ),
    ],
    list: None,
    joints: false,
    loads: &[&SMALL_ANTENNA],
    fields: &[&SKIN_CURRENT, &SKIN_CURRENT_NOW, &OWN_CURRENT],
    tables: &[
        TableForm {
            id: "on_body_sent",
            name: "f_ana_on_body_table",
            columns: &[
                ("ana_col_on_body_antenna", Q::Real),
                ("ana_col_antenna_directivity", Q::Real),
                ("ana_col_on_body_over_alone", Q::Real),
                ("ana_col_antenna_from_z", Q::Angle),
                ("ana_col_antenna_from_x", Q::Angle),
                ("ana_col_on_body_most", Q::MagneticField),
            ],
            of_steps: true,
        },
        TableForm {
            id: "on_body_heard",
            name: "f_ana_on_body_heard",
            columns: &[
                ("ana_col_antenna_one", Q::Real),
                ("ana_col_antenna_other", Q::Real),
                ("ana_col_on_body_heard", Q::Level),
                ("ana_col_on_body_heard_alone", Q::Level),
            ],
            of_steps: false,
        },
        TableForm {
            id: "own_shapes",
            name: "f_ana_on_body_own",
            columns: &[
                ("ana_col_own_value", Q::Real),
                ("ana_col_own_share", Q::Real),
                ("ana_col_own_stores", Q::Real),
            ],
            of_steps: true,
        },
    ],
    charts: &[ChartForm {
        id: "on_body_pattern",
        name: "f_ana_on_body_pattern",
        x: ("ana_col_antenna_angle", Q::Angle),
        // Over an antenna that sends evenly everywhere.
        y: ("ana_col_antenna_directivity", Q::Real),
        logarithmic: [false, false],
    }],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        // In dBi, as that of the Antenna study.
        told(
            "directivity",
            "ana_on_body_directivity",
            "Directivity",
            Q::Real,
        ),
        told(
            "over_alone",
            "ana_on_body_over_alone",
            "Power Over Alone",
            Q::Real,
        ),
        told(
            "per_wave",
            "ana_on_body_per_wave",
            "Edges in a Wave",
            Q::Real,
        ),
        told(
            "left_inside",
            "ana_on_body_left_inside",
            "Field Left Inside",
            Q::Real,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&SKIN_CURRENT)),
        Shown::Form(FieldId(&SKIN_CURRENT_NOW)),
        Shown::Form(FieldId(&OWN_CURRENT)),
    ],
    step: Some(("ana_on_body_picture", Q::Real)),
};
