// SPDX-License-Identifier: AGPL-3.0-or-later
//! Resonator study: at which frequencies a wave stays in a closed space, and
//! how long.

use super::{always, count, has_values, number, Q};
use super::{AROUND, FIELDS, LOST, OUTSIDE, PHASE, SHOWN, WAVE_MATERIAL, WAVE_WALL};
use crate::analysis::forms::{Moves, StudyForm, TableForm, Watched, PLAIN};
use crate::analysis::gives::{told, Given, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "resonator";

pub static RESONATOR: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Resonator",
        family: Family::Electric,
        question: "map_ask_resonator",
        command: "ana_case_resonator",
        prompt: "prompt_ana_case_resonator",
        basis: Basis::Own,
        loads: Some(super::ports::of_faces),
        has_values,
        needing: |_| Some(Needs::of(Needing::Waves)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "lowest")),
            SensorKind::Form(Watched::new(ID, "quality")),
        ],
        first_sensors: 2,
        refines: true,
        ..PLAIN
    },
    settings: &[
        count("modes", "f_ana_resonator_modes", [6, 1, 50], always),
        AROUND,
        OUTSIDE,
        number(
            "energy",
            "f_ana_resonator_energy",
            Q::Energy,
            [1e-6, 1e-18, 1e6],
        ),
        PHASE,
    ],
    list: None,
    joints: false,
    loads: &[&WAVE_WALL, &WAVE_MATERIAL],
    fields: FIELDS,
    tables: &[
        TableForm {
            id: "resonances",
            name: "f_ana_resonances",
            columns: &[
                ("ana_col_wave_frequency", Q::WaveFrequency),
                ("ana_col_wave_quality", Q::Real),
                ("ana_col_wave_quality_metal", Q::Real),
                ("ana_col_wave_quality_filling", Q::Real),
                ("ana_col_wave_strongest", Q::ElectricField),
            ],
            of_steps: true,
        },
        LOST,
    ],
    charts: &[],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "lowest",
            "ana_resonator_lowest",
            "Lowest Resonance",
            Q::WaveFrequency,
        ),
        told("quality", "ana_resonator_quality", "Quality", Q::Real),
        Given {
            several: true,
            ..told(
                "resonances",
                "ana_resonator_all",
                "Resonances",
                Q::WaveFrequency,
            )
        },
    ],
    fields: SHOWN,
    step: Some(("ana_col_wave_frequency", Q::WaveFrequency)),
};
