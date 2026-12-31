// SPDX-License-Identifier: AGPL-3.0-or-later
//! Body in a Wave: what bodies send back of a plane wave that meets them, and
//! what they take in.

use super::{always, choice, count, has_values, number, Q};
use super::{BY_MASS, FROM, LOST, PHASE, SHOWN, TISSUE, TO, WAVE_MATERIAL, WAVE_WALL};
use crate::analysis::forms::{ChartForm, Moves, StudyForm, TableForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "wave_body";
const HALF_TURN: f64 = std::f64::consts::PI;

const AREAS: ChartForm = ChartForm {
    id: "wave_body_areas",
    name: "f_ana_wave_body_areas",
    x: ("ana_col_wave_frequency", Q::WaveFrequency),
    y: ("ana_col_wave_body_area", Q::Area),
    logarithmic: [false, true],
};

pub static WAVE_BODY: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Body in a Wave",
        family: Family::Electric,
        question: "map_ask_wave_body",
        command: "ana_case_wave_body",
        prompt: "prompt_ana_case_wave_body",
        basis: Basis::Own,
        loads: Some(|l| l.is_form(WAVE_WALL.id) || l.is_form(WAVE_MATERIAL.id)),
        needs_load: None,
        has_values,
        needing: |_| Some(Needs::of(Needing::Waves)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "echo")),
            SensorKind::Form(Watched::new(ID, "sent_back")),
            SensorKind::Form(Watched::new(ID, "taken_in")),
            SensorKind::Form(Watched::new(ID, "by_mass")),
        ],
        first_sensors: 3,
        ..PLAIN
    },
    settings: &[
        FROM,
        TO,
        // Each is solved in full.
        count("points", "f_ana_wave_points", [1, 1, 200], always),
        number(
            "from_theta",
            "f_ana_wave_body_theta",
            Q::Angle,
            [0.0, 0.0, HALF_TURN],
        ),
        number(
            "from_phi",
            "f_ana_wave_body_phi",
            Q::Angle,
            [0.0, -HALF_TURN, HALF_TURN],
        ),
        choice(
            "turning",
            "f_ana_wave_body_field",
            &["straight", "right", "left"],
            &[
                "ana_wave_body_straight",
                "ana_wave_body_right",
                "ana_wave_body_left",
            ],
        ),
        super::Setting {
            when: |s| s.chosen("turning") == "straight",
            ..number(
                "tilt",
                "f_ana_wave_body_tilt",
                Q::Angle,
                [0.0, -HALF_TURN, HALF_TURN],
            )
        },
        // W/m².
        number(
            "density",
            "f_ana_wave_body_density",
            Q::HeatFlux,
            [10.0, 1e-9, 1e12],
        ),
        PHASE,
        number(
            "distance",
            "f_ana_antenna_distance",
            Q::Real,
            [0.35, 0.1, 5.0],
        ),
        TISSUE,
    ],
    list: None,
    joints: false,
    loads: &[&WAVE_WALL, &WAVE_MATERIAL],
    // They are those of the resonator.
    fields: &[],
    tables: &[
        TableForm {
            id: "wave_body",
            name: "f_ana_wave_body",
            columns: &[
                ("ana_col_wave_frequency", Q::WaveFrequency),
                ("ana_col_wave_body_echo", Q::Area),
                ("ana_col_wave_body_sent", Q::Area),
                ("ana_col_wave_body_taken", Q::Area),
                ("ana_col_wave_body_out", Q::Area),
            ],
            of_steps: true,
        },
        BY_MASS,
        LOST,
    ],
    charts: &[
        AREAS,
        ChartForm {
            id: "wave_body_around",
            name: "f_ana_wave_body_around",
            x: ("ana_col_antenna_angle", Q::Angle),
            ..AREAS
        },
    ],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("echo", "ana_wave_body_echo", "Area of the Echo", Q::Area),
        told("sent_back", "ana_wave_body_sent", "Area Sent Back", Q::Area),
        told("taken_in", "ana_wave_body_taken", "Area Taken In", Q::Area),
        // W/kg.
        told("by_mass", "ana_wave_by_mass", "Power by Mass", Q::Real),
    ],
    fields: SHOWN,
    step: None,
};
