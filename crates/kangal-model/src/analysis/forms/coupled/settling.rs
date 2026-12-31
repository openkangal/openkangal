// SPDX-License-Identifier: AGPL-3.0-or-later
//! Settling Ground study: ground full of water that gives way as the water leaves.

use super::{asked, count, field, holds, is_elastic, pushes};
use crate::analysis::forms::room::number;
use crate::analysis::forms::{
    ChartForm, FieldForm, FieldId, LoadForm, Moves, StudyForm, Symbol, TableForm, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "settling";
const DRAINED_ID: &str = "drained_faces";
const GROUND_ID: &str = "wet_ground";

static DRAINED: LoadForm = LoadForm {
    id: DRAINED_ID,
    base: "Drained Faces",
    command: "ana_drained_faces",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_settling_case",
};

static GROUND: LoadForm = LoadForm {
    id: GROUND_ID,
    base: "Wet Ground",
    command: "ana_wet_ground",
    faces: FacesNeeded::Some,
    settings: &[
        // mm/s: that of a clay.
        number("lets", "f_ana_wet_lets", Q::Real, [1e-6, 1e-12, 1e3]),
        number("young", "f_ana_wet_young", Q::Pressure, [0.0, 0.0, 1e6]),
        asked(
            number("poisson", "f_ana_wet_poisson", Q::Real, [0.3, 0.0, 0.49]),
            |s| s.get("young") > 0.0,
        ),
        // 1/MPa: 0.4 of pores with water of 2200 MPa.
        number("storage", "f_ana_wet_storage", Q::Real, [2e-4, 0.0, 10.0]),
        number("share", "f_ana_wet_share", Q::Real, [1.0, 0.01, 1.0]),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_settling_case",
};

static WATER: FieldForm = field(
    "pore_pressure",
    "ana_field_pore_pressure",
    Q::Pressure,
    false,
);

const TIME: (&str, Q) = ("ana_axis_settling_time", Q::Time);

const fn over_time(id: &'static str, name: &'static str, y: (&'static str, Q)) -> ChartForm {
    ChartForm {
        id,
        name,
        x: TIME,
        y,
        logarithmic: [false; 2],
    }
}

pub static SETTLING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Settling Ground",
        family: Family::Structure,
        question: "map_ask_settling",
        command: "ana_case_settling",
        prompt: "prompt_ana_case_settling",
        basis: Basis::Own,
        held: Held::Must,
        restraints: holds,
        loads: Some(|l| pushes(l) || l.is_form(DRAINED_ID) || l.is_form(GROUND_ID)),
        needs_load: Some((|l| l.is_form(DRAINED_ID), "ana_missing_drained")),
        has_values: is_elastic,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "settled")),
            SensorKind::Form(Watched::new(ID, "water")),
            SensorKind::Form(Watched::new(ID, "stress")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        // 30 days.
        number(
            "end",
            "f_ana_settling_end",
            Q::Time,
            [2_592_000.0, 1e-3, 1e12],
        ),
        count("steps", "f_ana_settling_steps", [40, 2, 1000]),
    ],
    list: None,
    joints: false,
    loads: &[&DRAINED, &GROUND],
    fields: &[&WATER],
    tables: &[TableForm {
        id: "course",
        name: "f_ana_settling_table",
        columns: &[
            ("ana_col_time", Q::Time),
            ("ana_col_settled", Q::Length),
            ("ana_col_water", Q::Pressure),
        ],
        of_steps: true,
    }],
    charts: &[
        over_time(
            "settled",
            "f_ana_settling_chart",
            ("ana_axis_settled", Q::Length),
        ),
        over_time(
            "water",
            "f_ana_settling_water_chart",
            ("ana_axis_water", Q::Pressure),
        ),
    ],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "settled",
            "ana_settling_settled",
            "Settling at the End",
            Q::Length,
        ),
        told(
            "water",
            "ana_settling_water",
            "Pressure of the Water at the End",
            Q::Pressure,
        ),
        told(
            "stress",
            "ana_settling_stress",
            "Largest Stress the Ground Carries",
            Q::Pressure,
        ),
    ],
    fields: &[
        Shown::Displacement,
        Shown::Form(FieldId(&WATER)),
        Shown::VonMises,
    ],
    step: Some(("ana_col_time", Q::Time)),
};
