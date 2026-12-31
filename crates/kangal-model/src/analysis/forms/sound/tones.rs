// SPDX-License-Identifier: AGPL-3.0-or-later
//! Room Sound study: how loud it is in a space at given frequencies, and what
//! a silencer keeps back (docs/design/sound.md).

use super::inside::{self, BORE, FILLED, INSIDE, SLIT};
use super::range::{FROM, SPACING, STEPS, TO, WEIGHTED};
use super::{
    number, AIR_PRESSURE, AIR_WARMTH, DENSITY, ELEMENTS, MEDIUM, ROOM_ABSORBER, ROOM_ENDLESS,
    ROOM_MICROPHONE, ROOM_OPENING, ROOM_POINT_SOURCE, ROOM_SOURCE, SPACE, SPEED, WATER_WARMTH,
};
use crate::analysis::forms::{
    always, ChartForm, FieldForm, FieldId, Moves, Setting, StudyForm, TableForm, Takes, Watched,
    PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "room_sound";

const fn field(id: &'static str, name: &'static str, quantity: Q, is_size: bool) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size,
        is_directed: false,
        small_is_bad: false,
    }
}

pub static SOUND_LEVEL: FieldForm = field("sound_level", "ana_sound_level", Q::Level, false);
/// How far the pressure swings to one side.
pub static SOUND_SIZE: FieldForm = field("sound_size", "ana_sound_size", Q::SoundPressure, true);
/// The pressure at the moment the sources are at their largest.
pub static SOUND_MOMENT: FieldForm =
    field("sound_moment", "ana_sound_moment", Q::SoundPressure, false);

pub static ROOM_SOUND: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Room Sound",
        family: Family::Sound,
        question: "map_ask_room_sound",
        command: "ana_case_room_sound",
        prompt: "prompt_ana_case_room_sound",
        basis: Basis::Own,
        needs_load: Some((
            |l| l.is_form(ROOM_SOURCE.id) || l.is_form(ROOM_POINT_SOURCE.id),
            "ana_missing_sound_source",
        )),
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "loudest")),
            SensorKind::Form(Watched::new(ID, "loudest_at")),
            SensorKind::Form(Watched::new(ID, "least_loss")),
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
        FILLED,
        BORE,
        SLIT,
        inside::resistivity(INSIDE),
        inside::open(INSIDE),
        inside::winding(INSIDE),
        inside::rubbing(INSIDE),
        inside::warming(INSIDE),
        number("loss", "f_ana_sound_loss", Q::Real, [0.002, 0.0, 0.5]),
        FROM,
        TO,
        SPACING,
        STEPS,
        WEIGHTED,
        Setting {
            id: "pictures",
            key: "f_ana_sound_pictures",
            takes: Takes::Count {
                usual: 6,
                least: 1,
                most: 40,
            },
            when: always,
        },
        ELEMENTS,
    ],
    list: None,
    joints: false,
    loads: &[
        &ROOM_SOURCE,
        &ROOM_ABSORBER,
        &ROOM_ENDLESS,
        &ROOM_POINT_SOURCE,
        &ROOM_MICROPHONE,
        &ROOM_OPENING,
    ],
    fields: &[&SOUND_LEVEL, &SOUND_SIZE, &SOUND_MOMENT],
    tables: &[
        TableForm {
            id: "pictures",
            name: "f_ana_room_sound_pictures",
            columns: &[
                ("ana_col_sound_frequency", Q::Frequency),
                ("ana_col_mean_level", Q::Level),
                ("ana_col_highest_level", Q::Level),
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
        TableForm {
            id: "ends",
            name: "f_ana_room_sound_ends",
            columns: &[
                ("ana_rep_name", Q::Real),
                ("ana_col_taken", Q::Real),
                ("ana_col_most_power", Q::Power),
                ("ana_col_loudest_at", Q::Frequency),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "levels",
            name: "f_ana_room_sound_chart",
            x: ("ana_col_sound_frequency", Q::Frequency),
            y: ("ana_sound_level", Q::Level),
            logarithmic: [true, false],
        },
        ChartForm {
            id: "loss",
            name: "f_ana_room_loss_chart",
            x: ("ana_col_sound_frequency", Q::Frequency),
            y: ("ana_sound_loss", Q::Level),
            logarithmic: [true, false],
        },
    ],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "loudest",
            "ana_sound_loudest",
            "Loudest Mean Level",
            Q::Level,
        ),
        told(
            "loudest_at",
            "ana_sound_loudest_at",
            "Loudest Frequency",
            Q::Frequency,
        ),
        told(
            "least_loss",
            "ana_sound_least_loss",
            "Least Transmission Loss",
            Q::Level,
        ),
        told(
            "least_loss_at",
            "ana_sound_least_loss_at",
            "Frequency of the Least Loss",
            Q::Frequency,
        ),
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
    fields: &[
        Shown::Form(FieldId(&SOUND_LEVEL)),
        Shown::Form(FieldId(&SOUND_SIZE)),
        Shown::Form(FieldId(&SOUND_MOMENT)),
    ],
    step: Some(("ana_sound_at", Q::Frequency)),
};
