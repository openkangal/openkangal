// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pattern in a Wave: bodies as one cell of a pattern that repeats without
//! end, and what it does to a plane wave.

use super::{always, choice, count, has_values, number, Setting, Settings, Takes, Q};
use super::{FROM, LOST, OUTSIDE, PHASE, SHOWN, TO, WAVE_MATERIAL, WAVE_WALL};
use crate::analysis::forms::{ChartForm, Moves, StudyForm, TableForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "wave_pattern";
const HALF_TURN: f64 = std::f64::consts::PI;
/// 89 degrees.
const FLATTEST: f64 = 89.0 / 180.0 * std::f64::consts::PI;
/// mm; 0: as the bodies.
const SIDE: [f64; 3] = [0.0, 0.0, 1e6];

fn over_frequency(s: &Settings) -> bool {
    s.chosen("over") == "frequency"
}

const SHARES: ChartForm = ChartForm {
    id: "wave_pattern_shares",
    name: "f_ana_wave_pattern_shares",
    x: ("ana_col_wave_frequency", Q::WaveFrequency),
    y: ("ana_col_wave_pattern_share", Q::Real),
    logarithmic: [false, false],
};

pub static WAVE_PATTERN: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Pattern in a Wave",
        family: Family::Electric,
        question: "map_ask_wave_pattern",
        command: "ana_case_wave_pattern",
        prompt: "prompt_ana_case_wave_pattern",
        basis: Basis::Own,
        loads: Some(|l| l.is_form(WAVE_WALL.id) || l.is_form(WAVE_MATERIAL.id)),
        needs_load: None,
        has_values,
        needing: |_| Some(Needs::of(Needing::Waves)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "back")),
            SensorKind::Form(Watched::new(ID, "through")),
            SensorKind::Form(Watched::new(ID, "taken")),
        ],
        first_sensors: 3,
        ..PLAIN
    },
    settings: &[
        choice(
            "over",
            "f_ana_wave_pattern_over",
            &["frequency", "angle"],
            &["ana_wave_pattern_frequency", "ana_wave_pattern_angle"],
        ),
        FROM,
        Setting {
            when: over_frequency,
            ..TO
        },
        number(
            "from_theta",
            "f_ana_wave_body_theta",
            Q::Angle,
            [0.0, 0.0, FLATTEST],
        ),
        Setting {
            when: |s| !over_frequency(s),
            ..number(
                "to_theta",
                "f_ana_wave_pattern_to_theta",
                Q::Angle,
                [HALF_TURN / 3.0, 0.0, FLATTEST],
            )
        },
        // Each is solved in full.
        count("points", "f_ana_wave_pattern_points", [1, 1, 200], always),
        number(
            "from_phi",
            "f_ana_wave_body_phi",
            Q::Angle,
            [0.0, -HALF_TURN, HALF_TURN],
        ),
        choice(
            "field",
            "f_ana_wave_body_field",
            &["across", "within"],
            &["ana_wave_pattern_across", "ana_wave_pattern_within"],
        ),
        number("side_x", "f_ana_wave_pattern_x", Q::Length, SIDE),
        number("side_y", "f_ana_wave_pattern_y", Q::Length, SIDE),
        number(
            "shift",
            "f_ana_wave_pattern_shift",
            Q::Length,
            [0.0, -1e6, 1e6],
        ),
        choice(
            "behind",
            "f_ana_wave_pattern_behind",
            &["empty", "goes_on", "metal"],
            &[
                "ana_wave_pattern_empty",
                "ana_wave_pattern_goes_on",
                "ana_wave_pattern_metal",
            ],
        ),
        Setting {
            when: |s| s.chosen("behind") == "metal",
            ..OUTSIDE
        },
        // W/m².
        number(
            "density",
            "f_ana_wave_body_density",
            Q::HeatFlux,
            [10.0, 1e-9, 1e12],
        ),
        PHASE,
        Setting {
            id: "stuff",
            key: "f_ana_wave_pattern_stuff_too",
            takes: Takes::Switch(false),
            when: |s| {
                over_frequency(s) && s.get("from_theta") == 0.0 && s.chosen("behind") == "empty"
            },
        },
    ],
    list: None,
    joints: false,
    loads: &[&WAVE_WALL, &WAVE_MATERIAL],
    // They are those of the resonator.
    fields: &[],
    tables: &[
        TableForm {
            id: "wave_pattern",
            name: "f_ana_wave_pattern",
            columns: &[
                ("ana_col_wave_frequency", Q::WaveFrequency),
                ("ana_col_wave_pattern_from", Q::Angle),
                ("ana_col_wave_pattern_back", Q::Real),
                ("ana_col_wave_pattern_through", Q::Real),
                ("ana_col_wave_pattern_taken", Q::Real),
                ("ana_col_wave_pattern_ways", Q::Real),
            ],
            of_steps: true,
        },
        TableForm {
            id: "wave_pattern_ways",
            name: "f_ana_wave_pattern_ways",
            columns: &[
                ("ana_col_wave_pattern_side", Q::Real),
                ("ana_col_wave_pattern_number", Q::Real),
                ("ana_col_wave_pattern_field", Q::Real),
                ("ana_col_wave_pattern_leaves", Q::Angle),
                ("ana_col_wave_pattern_share", Q::Real),
                ("ana_col_wave_phase", Q::Angle),
            ],
            of_steps: false,
        },
        TableForm {
            id: "wave_pattern_stuff",
            name: "f_ana_wave_pattern_stuff",
            columns: &[
                ("ana_col_wave_frequency", Q::WaveFrequency),
                ("ana_col_wave_pattern_e", Q::Real),
                ("ana_col_wave_pattern_e_lost", Q::Real),
                ("ana_col_wave_pattern_m", Q::Real),
                ("ana_col_wave_pattern_m_lost", Q::Real),
            ],
            of_steps: false,
        },
        LOST,
    ],
    charts: &[
        SHARES,
        ChartForm {
            id: "wave_pattern_angles",
            name: "f_ana_wave_pattern_angles",
            x: ("ana_col_wave_pattern_from", Q::Angle),
            ..SHARES
        },
        ChartForm {
            id: "wave_pattern_values",
            name: "f_ana_wave_pattern_values",
            y: ("ana_col_wave_pattern_value", Q::Real),
            ..SHARES
        },
    ],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("back", "ana_wave_pattern_back", "Part Sent Back", Q::Real),
        told(
            "through",
            "ana_wave_pattern_through",
            "Part Let Through",
            Q::Real,
        ),
        told("taken", "ana_wave_pattern_taken", "Part Taken In", Q::Real),
    ],
    fields: SHOWN,
    step: None,
};
