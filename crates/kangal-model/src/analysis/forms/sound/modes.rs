// SPDX-License-Identifier: AGPL-3.0-or-later
//! Room Resonances study: at which frequencies the air or liquid in a part
//! rings, and with which shapes of the pressure (docs/design/sound.md).

use super::{
    AIR_PRESSURE, AIR_WARMTH, DENSITY, ELEMENTS, MEDIUM, ROOM_OPENING, SPACE, SPEED, WATER_WARMTH,
};
use crate::analysis::forms::{
    always, FieldForm, FieldId, Moves, Setting, StudyForm, TableForm, Takes, Watched, PLAIN,
};
use crate::analysis::gives::{told, Given, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "room_modes";

/// The largest is 1; the sign says which places swing against each other.
pub static SHAPE: FieldForm = FieldForm {
    id: "sound_shape",
    name: "ana_sound_shape",
    quantity: Q::Real,
    is_size: false,
    is_directed: false,
    small_is_bad: false,
};

pub static ROOM_MODES: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Room Resonances",
        family: Family::Sound,
        question: "map_ask_room_modes",
        command: "ana_case_room_modes",
        prompt: "prompt_ana_case_room_modes",
        basis: Basis::Own,
        // The walls stand still, whatever they are made of.
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "lowest")),
            SensorKind::Form(Watched::new(ID, "good_up_to")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        SPACE,
        MEDIUM,
        AIR_WARMTH,
        AIR_PRESSURE,
        WATER_WARMTH,
        DENSITY,
        SPEED,
        Setting {
            id: "count",
            key: "f_ana_room_modes_count",
            takes: Takes::Count {
                usual: 10,
                least: 1,
                most: 100,
            },
            when: always,
        },
        ELEMENTS,
    ],
    list: None,
    joints: false,
    loads: &[&ROOM_OPENING],
    fields: &[&SHAPE],
    tables: &[TableForm {
        id: "resonances",
        name: "f_ana_room_modes_table",
        columns: &[
            ("ana_col_resonance", Q::Real),
            ("ana_col_sound_frequency", Q::Frequency),
            ("ana_col_wave_length", Q::Length),
            ("ana_col_per_wave", Q::Real),
        ],
        of_steps: true,
    }],
    charts: &[],
    moves: Moves::Swinging,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "lowest",
            "ana_sound_lowest",
            "Lowest Resonance",
            Q::Frequency,
        ),
        Given {
            several: true,
            ..told(
                "frequencies",
                "ana_sound_frequencies",
                "Resonances",
                Q::Frequency,
            )
        },
        told(
            "good_up_to",
            "ana_sound_good_up_to",
            "Mesh Good Up To",
            Q::Frequency,
        ),
        told(
            "volume",
            "ana_sound_volume",
            "Volume of the Space",
            Q::Volume,
        ),
        told("speed", "ana_sound_of_speed", "Speed of Sound", Q::Velocity),
    ],
    fields: &[Shown::Form(FieldId(&SHAPE))],
    step: Some(("ana_sound_resonance", Q::Frequency)),
};
