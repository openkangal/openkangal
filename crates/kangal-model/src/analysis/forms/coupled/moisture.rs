// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moisture and Swelling study: moisture wanders into plastics, makes them swell
//! and strains them.

use super::{count, field, holds, is_elastic, pushes};
use crate::analysis::forms::room::number;
use crate::analysis::forms::{
    ChartForm, FieldForm, FieldId, LoadForm, Moves, StudyForm, Symbol, TableForm, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "moisture";
const WET_ID: &str = "wet_faces";
const VALUES_ID: &str = "moisture_values";

static WET: LoadForm = LoadForm {
    id: WET_ID,
    base: "Wet Faces",
    command: "ana_wet_faces",
    faces: FacesNeeded::Some,
    // %. 0 dries them.
    settings: &[number(
        "full",
        "f_ana_wet_faces_full",
        Q::Real,
        [100.0, 0.0, 100.0],
    )],
    idle_without: &[],
    symbol: Symbol::Into,
    no_study: "err_ana_no_moisture_case",
};

static VALUES: LoadForm = LoadForm {
    id: VALUES_ID,
    base: "Moisture Values",
    command: "ana_moisture_values",
    faces: FacesNeeded::Some,
    settings: &[
        // mm²/s.
        number(
            "spreads",
            "f_ana_moisture_spreads",
            Q::Real,
            [1e-6, 1e-15, 1e3],
        ),
        number(
            "measured_at",
            "f_ana_moisture_measured_at",
            Q::Temperature,
            [296.15, 100.0, 1000.0],
        ),
        // kJ/mol; 0: the same at every temperature.
        number(
            "activation",
            "f_ana_moisture_activation",
            Q::Real,
            [0.0, 0.0, 500.0],
        ),
        // % of its weight.
        number("most", "f_ana_moisture_most", Q::Real, [1.0, 1e-6, 100.0]),
        number("swells", "f_ana_moisture_swells", Q::Real, [0.3, 0.0, 10.0]),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_moisture_case",
};

static SHARE: FieldForm = field("moisture_share", "ana_field_moisture", Q::Real, true);

pub static MOISTURE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Moisture and Swelling",
        family: Family::Structure,
        question: "map_ask_moisture",
        command: "ana_case_moisture",
        prompt: "prompt_ana_case_moisture",
        basis: Basis::Own,
        held: Held::CanFloat,
        restraints: holds,
        loads: Some(|l| pushes(l) || l.is_form(WET_ID) || l.is_form(VALUES_ID)),
        needs_load: Some((|l| l.is_form(WET_ID), "ana_missing_wet_faces")),
        has_values: is_elastic,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "taken")),
            SensorKind::Form(Watched::new(ID, "stress")),
            SensorKind::Form(Watched::new(ID, "moved")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        // 30 days.
        number(
            "end",
            "f_ana_moisture_end",
            Q::Time,
            [2_592_000.0, 1e-3, 1e12],
        ),
        count("steps", "f_ana_moisture_steps", [40, 2, 1000]),
        count("pictures", "f_ana_moisture_pictures", [10, 1, 100]),
        number("start", "f_ana_moisture_start", Q::Real, [0.0, 0.0, 100.0]),
    ],
    list: None,
    joints: false,
    loads: &[&WET, &VALUES],
    fields: &[&SHARE],
    tables: &[
        TableForm {
            id: "moments",
            name: "f_ana_moisture_moment_table",
            columns: &[
                ("ana_col_time", Q::Time),
                ("ana_col_moisture_stress", Q::Pressure),
                ("ana_col_moisture_moved", Q::Length),
            ],
            of_steps: true,
        },
        TableForm {
            id: "bodies",
            name: "f_ana_moisture_body_table",
            columns: &[
                ("ana_col_body", Q::Real),
                ("ana_col_moisture_mean", Q::Real),
                ("ana_col_moisture_part", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[ChartForm {
        id: "taken",
        name: "f_ana_moisture_chart",
        x: ("ana_axis_moisture_time", Q::Time),
        y: ("ana_axis_moisture_share", Q::Real),
        logarithmic: [false; 2],
    }],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "taken",
            "ana_moisture_taken",
            "Moisture at the End in %",
            Q::Real,
        ),
        told(
            "stress",
            "ana_moisture_stress",
            "Largest Stress",
            Q::Pressure,
        ),
        told("moved", "ana_moisture_moved", "Largest Way", Q::Length),
    ],
    fields: &[
        Shown::Form(FieldId(&SHARE)),
        Shown::VonMises,
        Shown::Displacement,
    ],
    step: Some(("ana_col_time", Q::Time)),
};
