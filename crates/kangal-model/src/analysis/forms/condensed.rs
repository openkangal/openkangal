// SPDX-License-Identifier: AGPL-3.0-or-later
//! Condensed Part study: a part brought down to the places it is joined at
//! and a few motions, for mechanisms whose parts bend, rotors on their housing
//! and other programs (docs/design/condensed-parts.md).

use super::PLAIN;
use super::{always, LoadForm, Moves, Setting, StudyForm, Symbol, TableForm, Takes, Watched};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice};
use crate::analysis::kinds::{Family, Held, Kind, Shows};
use crate::analysis::{FacesNeeded, Load, Restraint, SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "condensed";
const PLACE: &str = "kept_place";

/// The condensed parts a study takes; a mechanism up to three.
pub const CONDENSED_PART: &str = "condensed";
pub const CONDENSED_SECOND: &str = "condensed_second";
pub const CONDENSED_THIRD: &str = "condensed_third";

/// A condensed part that bends in a mechanism, or carries a rotor.
pub(in crate::analysis) const CONDENSED_FEED: Feed = Feed {
    what: CONDENSED_PART,
    name: "ana_feed_condensed",
    row: "f_ana_feed_condensed",
    needed: None,
    from: |s| s.kind.form().is_some_and(|f| f.of.id == ID),
    same_mesh: false,
    adds_up: false,
    choice: FeedChoice::Whole,
};
pub(super) const SECOND_FEED: Feed = Feed {
    what: CONDENSED_SECOND,
    row: "f_ana_feed_condensed_second",
    ..CONDENSED_FEED
};
pub(super) const THIRD_FEED: Feed = Feed {
    what: CONDENSED_THIRD,
    row: "f_ana_feed_condensed_third",
    ..CONDENSED_FEED
};
/// The part a rotor stands on.
pub(in crate::analysis) const HOUSING_FEED: Feed = Feed {
    row: "f_ana_feed_housing",
    ..CONDENSED_FEED
};

const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity,
            usual,
            least,
            most,
        },
        when: always,
    }
}

const fn count(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

const fn switch(id: &'static str, key: &'static str, on: bool) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(on),
        when: always,
    }
}

/// Faces other parts are joined to.
pub static KEPT_PLACE: LoadForm = LoadForm {
    id: PLACE,
    base: "Kept Place",
    command: "ana_kept_place",
    faces: FacesNeeded::Some,
    settings: &[Setting {
        id: "joins",
        key: "f_ana_cnd_joins",
        takes: Takes::Choice {
            ids: &["stiff", "mean"],
            keys: &["ana_cnd_stiff", "ana_cnd_mean"],
            usual: 0,
        },
        when: always,
    }],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_condensed",
};

pub static CONDENSED: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Condensed Part",
        family: Family::Vibration,
        question: "map_ask_condensed",
        command: "ana_case_condensed",
        prompt: "prompt_ana_case_condensed",
        held: Held::CanFloat,
        restraints: |r| {
            matches!(
                r,
                Restraint::Clamp | Restraint::SurfaceSlider | Restraint::Directions { .. }
            )
        },
        loads: Some(|l| {
            matches!(
                l,
                Load::Pressure(_)
                    | Load::DistributedForce(_)
                    | Load::NormalForce(_)
                    | Load::Acceleration(_)
                    | Load::Temperature(_)
            )
        }),
        needs_load: Some((|l| l.is_form(PLACE), "ana_missing_kept_place")),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |_| Some(Needs::of(Needing::Frequency)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "lowest")),
            SensorKind::Form(Watched::new(ID, "too_high")),
            SensorKind::Mass,
        ],
        first_sensors: 1,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "keeps",
            key: "f_ana_cnd_keeps",
            takes: Takes::Choice {
                ids: &["up_to", "count"],
                keys: &["ana_cnd_up_to", "ana_cnd_count"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: |s| s.chosen("keeps") == "up_to",
            ..number(
                "highest",
                "f_ana_cnd_highest",
                Q::Frequency,
                [1000.0, 1e-3, 1e7],
            )
        },
        Setting {
            when: |s| s.chosen("keeps") == "count",
            ..count("motions", "f_ana_cnd_motions", [10, 0, 200])
        },
        Setting {
            id: "way",
            key: "f_ana_cnd_way",
            takes: Takes::Choice {
                ids: &["held", "free"],
                keys: &["ana_cnd_held", "ana_cnd_free"],
                usual: 0,
            },
            when: always,
        },
        number("damping", "f_ana_cnd_damping", Q::Real, [1.0, 0.0, 50.0]),
        switch("bends", "f_ana_cnd_bends", true),
        Setting {
            when: |s| s.is_on("bends"),
            ..switch("stiffens", "f_ana_cnd_stiffens", true)
        },
        Setting {
            when: |s| s.is_on("bends"),
            ..number(
                "quickest",
                "f_ana_cnd_quickest",
                Q::Frequency,
                [2000.0, 1e-3, 1e7],
            )
        },
        switch("state", "f_ana_cnd_state", false),
        count("shown", "f_ana_cnd_shown", [6, 1, 50]),
    ],
    list: None,
    joints: false,
    loads: &[&KEPT_PLACE],
    fields: &[],
    tables: &[
        TableForm {
            id: "motions",
            name: "f_ana_cnd_table_motions",
            columns: &[
                ("ana_col_cnd_frequency", Q::Frequency),
                ("ana_col_cnd_too_high", Q::Real),
            ],
            of_steps: true,
        },
        TableForm {
            id: "places",
            name: "f_ana_cnd_table_places",
            columns: &[
                ("ana_col_cnd_place", Q::Real),
                ("ana_col_cnd_x", Q::Length),
                ("ana_col_cnd_y", Q::Length),
                ("ana_col_cnd_z", Q::Length),
            ],
            of_steps: false,
        },
    ],
    charts: &[],
    moves: Moves::Swinging,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("lowest", "ana_cnd_lowest", "Lowest Frequency", Q::Frequency),
        told(
            "too_high",
            "ana_cnd_too_high",
            "Frequency Too High",
            Q::Real,
        ),
        told(
            "left_out",
            "ana_cnd_left_out",
            "First Left Out",
            Q::Frequency,
        ),
        told("kept", "ana_cnd_kept", "Unknowns Kept", Q::Real),
        told("before", "ana_cnd_before", "Unknowns Before", Q::Real),
    ],
    fields: &[Shown::Displacement],
    step: Some(("ana_mode", Q::Frequency)),
};
