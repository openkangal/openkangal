// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gate Search study: from which place of its skin a plastic part fills with
//! the least pressure (docs/design/moulding.md, "The best gate").

use super::moulding::{has_melt, number, FILM, MELT, MOST, MOULD, OPENS, TIME};
use super::{always, FieldForm, FieldId, LoadForm, Moves, Setting, StudyForm, Symbol};
use super::{TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property};

const ID: &str = "gate_search";

/// Where a gate may be.
pub static GATE_FACES: LoadForm = LoadForm {
    id: "gate_faces",
    base: "Faces for Gates",
    command: "ana_gate_faces",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_gate_search",
};

/// The way to the farthest place over that from the best gate.
static REACH: FieldForm = FieldForm {
    id: "gate_reach",
    name: "ana_gate_reach",
    quantity: Q::Real,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

pub static GATE_SEARCH: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Gate Search",
        family: Family::Flow,
        question: "map_ask_gate_search",
        command: "ana_case_gate_search",
        prompt: "prompt_ana_case_gate_search",
        has_values: has_melt,
        needing: |_| Some(Needs::default().require(Property::MeltFlow)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "pressure")),
            SensorKind::Form(Watched::new(ID, "force")),
        ],
        first_sensors: 1,
        ..PLAIN
    },
    settings: &[
        MELT,
        MOULD,
        TIME,
        MOST,
        FILM,
        OPENS,
        number("width", "f_ana_gate_width", Q::Length, [2.0, 0.01, 1e4]),
        Setting {
            id: "tries",
            key: "f_ana_gate_tries",
            takes: Takes::Count {
                usual: 4,
                least: 1,
                most: 20,
            },
            when: always,
        },
    ],
    list: None,
    joints: false,
    loads: &[&GATE_FACES],
    fields: &[&REACH],
    tables: &[TableForm {
        id: "places",
        name: "f_ana_gate_places",
        columns: &[
            ("ana_col_mould_x", Q::Length),
            ("ana_col_mould_y", Q::Length),
            ("ana_col_mould_z", Q::Length),
            ("ana_col_mould_pressure", Q::Pressure),
            ("ana_col_mould_force", Q::Force),
            ("ana_col_mould_full", Q::Real),
        ],
        of_steps: false,
    }],
    charts: &[],
    moves: Moves::Loaded,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
        told(
            "pressure",
            "ana_gate_best_pressure",
            "Pressure at the Best Gate",
            Q::Pressure,
        ),
        told("force", "ana_mould_force", "Clamping Force", Q::Force),
        told("x", "ana_gate_best_x", "Best Gate, X", Q::Length),
        told("y", "ana_gate_best_y", "Best Gate, Y", Q::Length),
        told("z", "ana_gate_best_z", "Best Gate, Z", Q::Length),
    ],
    fields: &[Shown::Form(FieldId(&REACH))],
    step: None,
};
