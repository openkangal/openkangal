// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sent Sound study: how loud a swinging part is outside, how much power it
//! sends out and which way (docs/design/sound.md).

use super::{
    number, AIR_PRESSURE, AIR_WARMTH, DENSITY, ELEMENTS, MEDIUM, ROOM_MICROPHONE, SOUNDING_FACES,
    SOUND_LEVEL, SOUND_SIZE, SPEED, WATER_WARMTH,
};
use crate::analysis::forms::{
    always, ChartForm, FieldForm, FieldId, Moves, Setting, StudyForm, TableForm, Takes, Watched,
    PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::SWINGING_NEEDED;
use crate::analysis::kinds::{Family, Held, Kind, Shows};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "sent_sound";

/// How fast the skin moves out, peak; nothing on the ball around the part.
pub static SOUND_VELOCITY: FieldForm = FieldForm {
    id: "sound_velocity",
    name: "ana_sound_velocity",
    quantity: Q::Velocity,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

pub static SENT_SOUND: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Sent Sound",
        family: Family::Sound,
        question: "map_ask_sent_sound",
        command: "ana_case_sent_sound",
        prompt: "prompt_ana_case_sent_sound",
        held: Held::ByInputs,
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        feeds: &[SWINGING_NEEDED],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "loudest_power")),
            SensorKind::Form(Watched::new(ID, "loudest_at")),
            SensorKind::Form(Watched::new(ID, "good_up_to")),
        ],
        first_sensors: 2,
        reads_density: true,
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
            id: "around",
            key: "f_ana_sent_around",
            takes: Takes::Choice {
                ids: &["free", "floor", "surface", "wall"],
                keys: &[
                    "ana_sent_free",
                    "ana_sent_floor",
                    "ana_sent_surface",
                    "ana_sent_wall",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "axis",
            key: "f_ana_sent_axis",
            takes: Takes::Choice {
                ids: &["x", "y", "z"],
                keys: &["ana_toward_x", "ana_toward_y", "ana_toward_z"],
                usual: 2,
            },
            when: |s| matches!(s.chosen("around"), "floor" | "surface"),
        },
        Setting {
            when: |s| matches!(s.chosen("around"), "floor" | "surface"),
            ..number(
                "floor_at",
                "f_ana_sent_floor_at",
                Q::Length,
                [0.0, -1e6, 1e6],
            )
        },
        Setting {
            id: "pushed",
            key: "f_ana_sent_pushed",
            takes: Takes::Switch(true),
            when: always,
        },
        number(
            "distance",
            "f_ana_sent_distance",
            Q::Length,
            [1000.0, 1.0, 1e6],
        ),
        Setting {
            id: "weighted",
            key: "f_ana_sound_weighted",
            takes: Takes::Switch(false),
            when: always,
        },
        Setting {
            id: "pictures",
            key: "f_ana_sound_pictures",
            takes: Takes::Count {
                usual: 4,
                least: 1,
                most: 20,
            },
            when: always,
        },
        ELEMENTS,
    ],
    list: None,
    joints: false,
    loads: &[&SOUNDING_FACES, &ROOM_MICROPHONE],
    fields: &[&SOUND_VELOCITY],
    tables: &[
        TableForm {
            id: "pictures",
            name: "f_ana_room_sound_pictures",
            columns: &[
                ("ana_col_sound_frequency", Q::Frequency),
                ("ana_col_power", Q::Power),
                ("ana_col_power_level", Q::Level),
                ("ana_col_ball_level", Q::Level),
                ("ana_col_efficiency", Q::Real),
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
            id: "power",
            name: "f_ana_sent_power_chart",
            x: ("ana_col_sound_frequency", Q::Frequency),
            y: ("ana_col_power_level", Q::Level),
            logarithmic: [true, false],
        },
        ChartForm {
            id: "levels",
            name: "f_ana_sent_level_chart",
            x: ("ana_col_sound_frequency", Q::Frequency),
            y: ("ana_sound_level", Q::Level),
            logarithmic: [true, false],
        },
        ChartForm {
            id: "directions",
            name: "f_ana_sent_direction_chart",
            x: ("ana_sent_angle", Q::Angle),
            y: ("ana_sound_level", Q::Level),
            logarithmic: [false, false],
        },
    ],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "loudest_power",
            "ana_sent_loudest_power",
            "Highest Sound Power Level",
            Q::Level,
        ),
        told(
            "most_power",
            "ana_sent_most_power",
            "Most Sound Power",
            Q::Power,
        ),
        told(
            "loudest_at",
            "ana_sound_loudest_at",
            "Loudest Frequency",
            Q::Frequency,
        ),
        told(
            "lowest",
            "ana_sent_lowest",
            "Lowest Natural Alone",
            Q::Frequency,
        ),
        told(
            "lowest_pushed",
            "ana_sent_lowest_pushed",
            "Lowest Natural Pushed",
            Q::Frequency,
        ),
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
        Shown::Form(FieldId(&SOUND_VELOCITY)),
    ],
    step: Some(("ana_sound_at", Q::Frequency)),
};
