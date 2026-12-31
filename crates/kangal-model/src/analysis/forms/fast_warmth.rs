// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fast Warmth study: the temperatures of a body for any course of its power,
//! learned from one run over time (docs/design/fast-models.md, "Warmth").

use super::shape::number;
use super::{ChartForm, Moves, Setting, Settings, StudyForm, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows, StudyKind};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "fast_warmth";

/// The run it learns from, and one it is tested with.
pub const TAUGHT: &str = "taught_warmth";
pub const TESTED: &str = "tested_warmth";

const fn run(
    what: &'static str,
    name: &'static str,
    row: &'static str,
    needed: Option<&'static str>,
) -> Feed {
    Feed {
        what,
        name,
        row,
        needed,
        from: |s| matches!(s.kind, StudyKind::HeatOverTime(_)),
        same_mesh: true,
        adds_up: false,
        choice: FeedChoice::Whole,
    }
}

fn pulses(s: &Settings) -> bool {
    s.chosen("power") == "pulses"
}

fn no_table(s: &Settings) -> bool {
    s.chosen("power") != "table"
}

pub static FAST_WARMTH: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Fast Warmth",
        family: Family::Heat,
        question: "map_ask_fast_warmth",
        command: "ana_case_fast_warmth",
        prompt: "prompt_ana_case_fast_warmth",
        basis: Basis::Solutions,
        held: Held::ByInputs,
        has_values: |_| true,
        feeds: &[
            run(
                TAUGHT,
                "ana_feed_taught_warmth",
                "f_ana_feed_taught_warmth",
                Some("ana_missing_taught_warmth"),
            ),
            run(
                TESTED,
                "ana_feed_tested_warmth",
                "f_ana_feed_tested_warmth",
                None,
            ),
        ],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "highest")),
            SensorKind::Form(Watched::new(ID, "error")),
            SensorKind::Form(Watched::new(ID, "resistance")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "power",
            key: "f_ana_fast_power",
            takes: Takes::Choice {
                ids: &["on", "pulses", "table"],
                keys: &["ana_fast_on", "ana_fast_pulses", "ana_fast_table"],
                usual: 0,
            },
            when: super::always,
        },
        Setting {
            when: no_table,
            ..number("times", "f_ana_fast_times", Q::Real, [1.0, 0.0, 1e6])
        },
        Setting {
            when: pulses,
            ..number("on", "f_ana_fast_for", Q::Time, [1.0, 1e-9, 1e9])
        },
        Setting {
            when: pulses,
            ..number("off", "f_ana_fast_pause", Q::Time, [1.0, 1e-9, 1e9])
        },
        // 0: as long as the run it learns from.
        Setting {
            when: no_table,
            ..number("length", "f_ana_fast_length", Q::Time, [0.0, 0.0, 1e12])
        },
        number("wished", "f_ana_fast_wished", Q::Real, [2.0, 0.01, 50.0]),
        Setting {
            id: "moments",
            key: "f_ana_fast_moments",
            takes: Takes::Count {
                usual: 40,
                least: 2,
                most: 400,
            },
            when: super::always,
        },
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "network",
            name: "f_ana_fast_network",
            columns: &[
                ("ana_col_fast_time", Q::Time),
                ("ana_col_fast_resistance", Q::Real),
                ("ana_col_fast_store", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "ladder",
            name: "f_ana_fast_ladder",
            columns: &[
                ("ana_col_fast_store", Q::Real),
                ("ana_col_fast_resistance", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "course",
            name: "f_ana_fast_course",
            x: ("ana_axis_fast_time", Q::Time),
            y: ("ana_axis_fast_warmest", Q::Temperature),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "taught",
            name: "f_ana_fast_taught",
            x: ("ana_axis_fast_time", Q::Time),
            y: ("ana_axis_fast_warmest", Q::Temperature),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "highest",
            "ana_fast_highest",
            "Highest Temperature",
            Q::Temperature,
        ),
        told(
            "highest_at",
            "ana_fast_highest_at",
            "Time of the Highest",
            Q::Time,
        ),
        // K/W.
        told(
            "resistance",
            "ana_fast_resistance",
            "Thermal Resistance",
            Q::Real,
        ),
        told(
            "power",
            "ana_fast_learned",
            "Power It Learned From",
            Q::Power,
        ),
        told("slowest", "ana_fast_slowest", "Slowest Time", Q::Time),
        // Percent.
        told("error", "ana_fast_error", "Told Error", Q::Real),
    ],
    fields: &[Shown::Temperature],
    step: Some(("ana_col_time", Q::Time)),
};
