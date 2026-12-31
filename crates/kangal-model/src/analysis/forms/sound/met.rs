// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound on a Body study: sound from far away meets a hard part in the open
//! (docs/design/sound.md, "Sound from outside").

use super::range::{FROM, SPACING, STEPS, TO, WEIGHTED};
use super::{
    number, AIR_PRESSURE, AIR_WARMTH, DENSITY, ELEMENTS, MEDIUM, ROOM_MICROPHONE, SOUND_LEVEL,
    SOUND_SIZE, SPEED, WATER_WARMTH,
};
use crate::analysis::forms::{
    always, ChartForm, FieldId, Moves, Setting, StudyForm, TableForm, Takes, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "sound_on_body";

pub static SOUND_ON_BODY: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Sound on a Body",
        family: Family::Sound,
        question: "map_ask_sound_on_body",
        command: "ana_case_sound_on_body",
        prompt: "prompt_ana_case_sound_on_body",
        basis: Basis::Own,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "most_gain")),
            SensorKind::Form(Watched::new(ID, "most_gain_at")),
        ],
        first_sensors: 1,
        ..PLAIN
    },
    settings: &[
        MEDIUM,
        AIR_WARMTH,
        AIR_PRESSURE,
        WATER_WARMTH,
        DENSITY,
        SPEED,
        Setting {
            id: "way",
            key: "f_ana_met_way",
            takes: Takes::Choice {
                ids: &["x", "-x", "y", "-y", "z", "-z", "all"],
                keys: &[
                    "ana_met_x",
                    "ana_met_x_back",
                    "ana_met_y",
                    "ana_met_y_back",
                    "ana_met_z",
                    "ana_met_z_back",
                    "ana_met_all",
                ],
                usual: 0,
            },
            when: always,
        },
        number(
            "pressure",
            "f_ana_room_wave_pressure",
            Q::SoundPressure,
            [1.0, 1e-6, 1e5],
        ),
        FROM,
        TO,
        Setting {
            takes: Takes::Choice {
                ids: &["even", "thirds"],
                keys: &["ana_sound_even", "ana_sound_thirds"],
                usual: 1,
            },
            ..SPACING
        },
        Setting {
            takes: Takes::Count {
                usual: 20,
                least: 2,
                most: 500,
            },
            ..STEPS
        },
        WEIGHTED,
        ELEMENTS,
    ],
    list: None,
    joints: false,
    loads: &[&ROOM_MICROPHONE],
    fields: &[],
    tables: &[
        TableForm {
            id: "pictures",
            name: "f_ana_met_steps",
            columns: &[
                ("ana_col_sound_frequency", Q::Frequency),
                ("ana_col_highest_level", Q::Level),
                ("ana_col_mean_level", Q::Level),
                ("ana_col_gain", Q::Level),
            ],
            of_steps: true,
        },
        TableForm {
            id: "microphones",
            name: "f_ana_room_sound_microphones",
            columns: &[
                ("ana_rep_name", Q::Real),
                ("ana_col_highest_level", Q::Level),
                ("ana_col_loudest_at", Q::Frequency),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "levels",
            name: "f_ana_met_chart",
            x: ("ana_col_sound_frequency", Q::Frequency),
            y: ("ana_sound_level", Q::Level),
            logarithmic: [true, false],
        },
        ChartForm {
            id: "microphones",
            name: "f_ana_sent_level_chart",
            x: ("ana_col_sound_frequency", Q::Frequency),
            y: ("ana_sound_level", Q::Level),
            logarithmic: [true, false],
        },
    ],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "most_gain",
            "ana_met_most_gain",
            "Most Above The Wave",
            Q::Level,
        ),
        told(
            "most_gain_at",
            "ana_met_most_gain_at",
            "Most Above The Wave At",
            Q::Frequency,
        ),
        told("alone", "ana_met_alone", "Wave Alone", Q::Level),
        told(
            "good_up_to",
            "ana_sound_good_up_to",
            "Mesh Good Up To",
            Q::Frequency,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&SOUND_LEVEL)),
        Shown::Form(FieldId(&SOUND_SIZE)),
    ],
    step: Some(("ana_sound_at", Q::Frequency)),
};
