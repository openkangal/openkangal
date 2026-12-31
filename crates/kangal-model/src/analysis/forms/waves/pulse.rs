// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pulse through a Wall: what a wall of bodies that repeats sideways sends back of a wave
//! and lets through, over a band from one run over time (docs/design/waves-over-time.md).

use super::{always, choice, count, has_values, number, FROM, Q, SHOWN_AT, TO};
use super::{WAVE_ELECTRIC, WAVE_MATERIAL};
use crate::analysis::forms::{ChartForm, FieldId, Moves, StudyForm, TableForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{SensorKind, Shown};
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "wave_pulse";
const FAR: f64 = 1e6;

pub static WAVE_PULSE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Pulse through a Wall",
        family: Family::Electric,
        question: "map_ask_wave_pulse",
        command: "ana_case_wave_pulse",
        prompt: "prompt_ana_case_wave_pulse",
        basis: Basis::Own,
        loads: Some(|l| l.is_form(WAVE_MATERIAL.id)),
        needs_load: None,
        has_values,
        needing: |_| Some(Needs::of(Needing::Waves)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "through")),
            SensorKind::Form(Watched::new(ID, "back")),
            SensorKind::Form(Watched::new(ID, "kept")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        choice(
            "along",
            "f_ana_wave_pulse_along",
            &["x", "y", "z"],
            &["ana_wave_pulse_x", "ana_wave_pulse_y", "ana_wave_pulse_z"],
        ),
        // The usual one stands across the usual way.
        choice(
            "field",
            "f_ana_wave_pulse_field",
            &["y", "z", "x"],
            &["ana_wave_pulse_y", "ana_wave_pulse_z", "ana_wave_pulse_x"],
        ),
        number(
            "apart",
            "f_ana_wave_pulse_apart",
            Q::Length,
            [0.0, 0.0, FAR],
        ),
        number(
            "apart_across",
            "f_ana_wave_pulse_apart_across",
            Q::Length,
            [0.0, 0.0, FAR],
        ),
        FROM,
        TO,
        count("points", "f_ana_wave_points", [101, 2, 2001], always),
        SHOWN_AT,
        // W/m².
        number(
            "density",
            "f_ana_wave_body_density",
            Q::HeatFlux,
            [10.0, 1e-9, 1e12],
        ),
        count("in_a_wave", "f_ana_wave_pulse_bricks", [20, 6, 100], always),
    ],
    list: None,
    joints: false,
    loads: &[&WAVE_MATERIAL],
    // It is that of the resonator.
    fields: &[],
    tables: &[TableForm {
        id: "wave_pulse",
        name: "f_ana_wave_pulse",
        columns: &[
            ("ana_col_wave_frequency", Q::WaveFrequency),
            ("ana_col_wave_pulse_back", Q::Level),
            ("ana_col_wave_pulse_through", Q::Level),
            ("ana_col_wave_pulse_kept", Q::Real),
        ],
        of_steps: false,
    }],
    charts: &[
        ChartForm {
            id: "wave_pulse_levels",
            name: "f_ana_wave_pulse_levels",
            x: ("ana_col_wave_frequency", Q::WaveFrequency),
            y: ("ana_axis_wave_pulse_level", Q::Level),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "wave_pulse_time",
            name: "f_ana_wave_pulse_time",
            x: ("ana_axis_wave_nanoseconds", Q::Real),
            y: ("ana_axis_wave_pulse_field", Q::Real),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Loaded,
    // Its bricks follow the wave.
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "through",
            "ana_wave_pulse_through",
            "Most Let Through",
            Q::Level,
        ),
        told(
            "through_at",
            "ana_wave_pulse_through_at",
            "Frequency of It",
            Q::WaveFrequency,
        ),
        told("back", "ana_wave_pulse_back", "Most Sent Back", Q::Level),
        told(
            "kept",
            "ana_wave_pulse_kept",
            "Most Kept in Percent",
            Q::Real,
        ),
    ],
    fields: &[Shown::Form(FieldId(&WAVE_ELECTRIC))],
    step: None,
};
