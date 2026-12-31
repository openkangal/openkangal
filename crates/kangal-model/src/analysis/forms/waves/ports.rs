// SPDX-License-Identifier: AGPL-3.0-or-later
//! Waves Through Ports: what of a wave comes back and what goes through, over
//! a range of frequencies.

use super::choice;
use super::{has_values, Q};
use super::{ACCURACY, AROUND, FROM, OUTSIDE, PHASE, POINTS, POWER, REFER, SHOWN};
use super::{BALANCE, LOST, MODES, PARAMETERS, SHOWN_AT, TO, WAVE_GAP, WAVE_PORT};
use super::{WAVE_MATERIAL, WAVE_WALL};
use crate::analysis::forms::{ChartForm, Moves, Setting, StudyForm, TableForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{Load, SensorKind};
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "wave_ports";

pub(super) fn is_port(l: &Load) -> bool {
    l.is_form(WAVE_PORT.id) || l.is_form(WAVE_GAP.id)
}

pub(super) fn of_faces(l: &Load) -> bool {
    l.is_form(WAVE_WALL.id) || l.is_form(WAVE_MATERIAL.id)
}

/// One picture for each port, or one with all of them driven.
pub(super) const DRIVEN: Setting = choice(
    "driven",
    "f_ana_wave_driven",
    &["alone", "together"],
    &["ana_wave_driven_alone", "ana_wave_driven_together"],
);

pub(super) const TOGETHER: TableForm = TableForm {
    id: "wave_together",
    name: "f_ana_wave_together",
    columns: &[
        ("ana_col_wave_port", Q::Real),
        ("ana_col_wave_comes", Q::Power),
        ("ana_col_wave_ahead", Q::Angle),
        ("ana_col_wave_goes_back", Q::Level),
    ],
    of_steps: false,
};

/// With two ports each driven as one.
pub(super) const PAIRS: TableForm = TableForm {
    id: "wave_pairs",
    name: "f_ana_wave_pairs",
    columns: PARAMETERS.columns,
    of_steps: false,
};
pub(super) const PAIR_LEVELS: ChartForm = ChartForm {
    id: "wave_pair_levels",
    name: "f_ana_wave_pairs",
    ..LEVELS
};

pub(super) const LEVELS: ChartForm = ChartForm {
    id: "wave_levels",
    name: "f_ana_wave_levels",
    x: ("ana_col_wave_frequency", Q::WaveFrequency),
    y: ("ana_col_wave_level", Q::Level),
    logarithmic: [false, false],
};
pub(super) const PHASES: ChartForm = ChartForm {
    id: "wave_phases",
    name: "f_ana_wave_phases",
    y: ("ana_col_wave_phase", Q::Angle),
    ..LEVELS
};

pub static WAVE_PORTS: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Waves Through Ports",
        family: Family::Electric,
        question: "map_ask_wave_ports",
        command: "ana_case_wave_ports",
        prompt: "prompt_ana_case_wave_ports",
        basis: Basis::Own,
        loads: Some(|l| is_port(l) || of_faces(l)),
        needs_load: Some((is_port, "ana_missing_wave_port")),
        has_values,
        needing: |_| Some(Needs::of(Needing::Waves)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "least_back")),
            SensorKind::Form(Watched::new(ID, "least_back_at")),
            SensorKind::Form(Watched::new(ID, "back")),
            SensorKind::Form(Watched::new(ID, "through")),
        ],
        first_sensors: 2,
        refines: true,
        ..PLAIN
    },
    settings: &[
        FROM, TO, POINTS, ACCURACY, AROUND, OUTSIDE, SHOWN_AT, DRIVEN, POWER, PHASE, REFER,
    ],
    list: None,
    joints: false,
    loads: &[&WAVE_PORT, &WAVE_GAP, &WAVE_WALL, &WAVE_MATERIAL],
    // They are those of the resonator.
    fields: &[],
    tables: &[BALANCE, TOGETHER, PARAMETERS, PAIRS, MODES, LOST],
    charts: &[LEVELS, PHASES, PAIR_LEVELS],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "least_back",
            "ana_wave_least_back",
            "Least Reflection",
            Q::Level,
        ),
        told(
            "least_back_at",
            "ana_wave_least_back_at",
            "Frequency of Least Reflection",
            Q::WaveFrequency,
        ),
        told("back", "ana_wave_back", "Reflection", Q::Level),
        told("through", "ana_wave_through", "Transmission", Q::Level),
    ],
    fields: SHOWN,
    step: None,
};
