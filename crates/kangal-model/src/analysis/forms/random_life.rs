// SPDX-License-Identifier: AGPL-3.0-or-later
//! Random Fatigue study: how long a part lasts under the random vibration of
//! another study (docs/design/fatigue.md, "Random vibration").

use super::{always, FieldForm, FieldId, Moves, Setting, StudyForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows, StudyKind};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "random_life";

/// The stresses of a random vibration, with how often they come.
pub const RANDOM_STRESS: &str = "random_stress";
/// The stresses of a part that swings at one frequency, or while the frequency
/// runs through a range.
pub const SWUNG_STRESS: &str = "swung_stress";

impl crate::analysis::Study {
    /// Can it do without the result `what` because it has another one?
    pub fn has_instead(&self, what: &str) -> bool {
        what == RANDOM_STRESS && self.input(SWUNG_STRESS).is_some()
    }
}

const fn field(id: &'static str, name: &'static str, small_is_bad: bool) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity: Q::Real,
        is_size: true,
        is_directed: false,
        small_is_bad,
    }
}

/// The share of the life after the time wanted, and the hours until it breaks.
pub static RANDOM_USED: FieldForm = field("random_used", "ana_field_random_used", false);
pub static RANDOM_HOURS: FieldForm = field("random_hours", "ana_field_random_hours", true);
/// How often the stress comes up through zero, 1/s, and that over the number
/// of its peaks. A Random Vibration study keeps them for this one.
pub static RANDOM_PACE: FieldForm = field("random_pace", "ana_field_random_pace", false);
pub static RANDOM_REGULAR: FieldForm = field("random_regular", "ana_field_random_regular", false);

/// How the cycles of the stress are spread, from the moments of its spectrum.
pub static RANDOM_MIDDLE: FieldForm = field("random_middle", "ana_field_random_middle", false);

/// Kept by a Harmonic Response study that runs through its frequencies: so many
/// cycles at its largest stress do as much as one run, for an S-N curve of the
/// slope 3, 4, 6, 9 and 14.
pub static SWEPT_CYCLES: [FieldForm; 5] = [
    field("swept_cycles_3", "ana_field_swept_3", false),
    field("swept_cycles_4", "ana_field_swept_4", false),
    field("swept_cycles_6", "ana_field_swept_6", false),
    field("swept_cycles_9", "ana_field_swept_9", false),
    field("swept_cycles_14", "ana_field_swept_14", false),
];

const fn number(id: &'static str, key: &'static str, [usual, least, most]: [f64; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity: Q::Real,
            usual,
            least,
            most,
        },
        when: always,
    }
}

pub static RANDOM_LIFE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Random Fatigue",
        family: Family::Life,
        question: "map_ask_random_life",
        command: "ana_case_random_life",
        prompt: "prompt_ana_case_random_life",
        basis: Basis::Solutions,
        held: Held::ByInputs,
        has_values: |_| true,
        needing: |_| Some(Needs::of(Needing::Fatigue)),
        feeds: &[
            Feed {
                what: RANDOM_STRESS,
                name: "ana_feed_random_stress",
                row: "f_ana_feed_random_stress",
                needed: Some("ana_missing_random_stress"),
                from: |s| matches!(s.kind, StudyKind::Random(_)),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Whole,
            },
            Feed {
                what: SWUNG_STRESS,
                name: "ana_feed_swung_stress",
                row: "f_ana_feed_swung_stress",
                needed: None,
                from: |s| matches!(s.kind, StudyKind::Harmonic(_)),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Whole,
            },
        ],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "used")),
            SensorKind::Form(Watched::new(ID, "hours")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        number("hours", "f_ana_random_hours", [1.0, 1e-6, 1e9]),
        Setting {
            id: "band",
            key: "f_ana_random_band",
            takes: Takes::Choice {
                ids: &["wide", "narrow", "dirlik"],
                keys: &["ana_band_wide", "ana_band_narrow", "ana_band_dirlik"],
                usual: 0,
            },
            when: always,
        },
        number("highest", "f_ana_random_highest", [5.0, 2.0, 10.0]),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[
        &RANDOM_USED,
        &RANDOM_HOURS,
        &RANDOM_PACE,
        &RANDOM_REGULAR,
        &RANDOM_MIDDLE,
        &SWEPT_CYCLES[0],
        &SWEPT_CYCLES[1],
        &SWEPT_CYCLES[2],
        &SWEPT_CYCLES[3],
        &SWEPT_CYCLES[4],
    ],
    tables: &[],
    charts: &[],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("used", "ana_random_used", "Random Life Used", Q::Real),
        told("hours", "ana_random_hours", "Random Life", Q::Real),
        told(
            "pace",
            "ana_random_pace",
            "Stress Cycles Per Second",
            Q::Real,
        ),
        told("rms", "ana_random_rms", "Rms Stress There", Q::Pressure),
        told(
            "sine",
            "ana_random_sine",
            "Swinging Stress There",
            Q::Pressure,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&RANDOM_USED)),
        Shown::Form(FieldId(&RANDOM_HOURS)),
        Shown::Form(FieldId(&RANDOM_PACE)),
        Shown::Form(FieldId(&RANDOM_REGULAR)),
    ],
    step: None,
};
