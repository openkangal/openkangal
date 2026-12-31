// SPDX-License-Identifier: AGPL-3.0-or-later
//! Filled Part study: the frequencies of a part together with the air or
//! liquid it holds, such as a tank (docs/design/sound.md).

use super::{
    number, AIR_PRESSURE, AIR_WARMTH, DENSITY, ELEMENTS, MEDIUM, ROOM_OPENING, SOUND_SHAPE, SPEED,
    WATER_WARMTH,
};
use crate::analysis::forms::{
    always, FieldId, Moves, Setting, StudyForm, TableForm, Takes, Watched, PLAIN,
};
use crate::analysis::gives::{told, Given, Gives};
use crate::analysis::graph::LOADED_FEED;
use crate::analysis::kinds::{Family, Held, Kind, Shows, StudyKind};
use crate::analysis::{Restraint, SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "filled_part";

pub static FILLED_PART: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Filled Part",
        family: Family::Sound,
        question: "map_ask_filled_part",
        command: "ana_case_filled_part",
        prompt: "prompt_ana_case_filled_part",
        held: Held::Must,
        restraints: Restraint::holds_both_ways,
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        feeds: &[LOADED_FEED],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "lowest")),
            SensorKind::Form(Watched::new(ID, "lowest_empty")),
            SensorKind::Mass,
        ],
        first_sensors: 2,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        Setting {
            // Most parts that are heavy with what they hold hold a liquid.
            takes: Takes::Choice {
                ids: &["air", "water", "own"],
                keys: &["ana_sound_air", "ana_sound_water", "ana_sound_own"],
                usual: 1,
            },
            ..MEDIUM
        },
        AIR_WARMTH,
        AIR_PRESSURE,
        WATER_WARMTH,
        DENSITY,
        SPEED,
        Setting {
            id: "fill",
            key: "f_ana_filled_fill",
            takes: Takes::Choice {
                ids: &["full", "level"],
                keys: &["ana_filled_full", "ana_filled_level"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "up",
            key: "f_ana_filled_up",
            takes: Takes::Choice {
                ids: &["x", "y", "z"],
                keys: &["ana_toward_x", "ana_toward_y", "ana_toward_z"],
                usual: 2,
            },
            when: |s| s.chosen("fill") == "level",
        },
        Setting {
            when: |s| s.chosen("fill") == "level",
            ..number("level", "f_ana_filled_level", Q::Length, [0.0, -1e6, 1e6])
        },
        Setting {
            id: "surface",
            key: "f_ana_filled_surface",
            takes: Takes::Choice {
                ids: &["still", "sloshes"],
                keys: &["ana_filled_still", "ana_filled_sloshes"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "modes",
            key: "f_ana_filled_modes",
            takes: Takes::Count {
                usual: StudyKind::MODES as u32,
                least: 1,
                most: StudyKind::MOST_MODES as u32,
            },
            when: always,
        },
        ELEMENTS,
    ],
    list: None,
    joints: false,
    loads: &[&ROOM_OPENING],
    fields: &[],
    tables: &[TableForm {
        id: "modes",
        name: "f_ana_filled_table",
        columns: &[
            ("ana_col_resonance", Q::Real),
            ("ana_col_sound_frequency", Q::Frequency),
            ("ana_col_in_part", Q::Real),
            ("ana_col_who_swings", Q::Real),
        ],
        of_steps: true,
    }],
    charts: &[],
    moves: Moves::Swinging,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("lowest", "ana_filled_lowest", "Lowest Filled", Q::Frequency),
        told(
            "lowest_empty",
            "ana_filled_lowest_empty",
            "Lowest Empty",
            Q::Frequency,
        ),
        Given {
            several: true,
            ..told(
                "frequencies",
                "ana_filled_frequencies",
                "Filled Frequencies",
                Q::Frequency,
            )
        },
        told(
            "held_mass",
            "ana_filled_mass",
            "Mass of the Filling",
            Q::Mass,
        ),
        told(
            "good_up_to",
            "ana_sound_good_up_to",
            "Mesh Good Up To",
            Q::Frequency,
        ),
    ],
    fields: &[Shown::Displacement, Shown::Form(FieldId(&SOUND_SHAPE))],
    step: Some(("ana_mode", Q::Frequency)),
};
