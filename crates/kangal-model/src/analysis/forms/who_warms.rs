// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who Warms Whom study: what each heat of a Steady Heat study does to the warm
//! places, and each body against its limit (docs/design/cooling-items.md).

use super::shape::number;
use super::{always, ListForm, Moves, Setting, StudyForm, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice};
use crate::analysis::kinds::{Family, Kind, Shows, StudyKind};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "who_warms_whom";

/// The study whose heats are told apart.
pub const HEATS: &str = "told_heats";

/// What each body may have.
const BODIES: ListForm = ListForm {
    key: "f_ana_whom_bodies",
    settings: &[
        Setting {
            id: "limited",
            key: "f_ana_whom_limited",
            takes: Takes::Switch(false),
            when: always,
        },
        Setting {
            when: |s| s.is_on("limited"),
            ..number(
                "limit",
                "f_ana_whom_limit",
                Q::Temperature,
                [358.15, 1.0, 5000.0],
            )
        },
        // K/W from the inside of a component to its case; 0: the body itself.
        Setting {
            when: |s| s.is_on("limited"),
            ..number("inside", "f_ana_whom_inside", Q::Real, [0.0, 0.0, 1e6])
        },
    ],
};

pub static WHO_WARMS_WHOM: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Who Warms Whom",
        family: Family::Heat,
        question: "map_ask_who_warms_whom",
        command: "ana_case_who_warms_whom",
        prompt: "prompt_ana_case_who_warms_whom",
        has_values: |_| true,
        needing: |_| Some(Needs::of(Needing::ThermalSteady)),
        feeds: &[Feed {
            what: HEATS,
            name: "ana_feed_told_heats",
            row: "f_ana_feed_told_heats",
            needed: Some("ana_missing_told_heats"),
            from: |s| matches!(s.kind, StudyKind::HeatSteady),
            same_mesh: true,
            adds_up: false,
            choice: FeedChoice::Whole,
        }],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "share")),
            SensorKind::Form(Watched::new(ID, "reserve")),
            SensorKind::Form(Watched::new(ID, "highest")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[number(
        "air",
        "f_ana_whom_air",
        Q::Temperature,
        [293.15, 1.0, 5000.0],
    )],
    list: Some(BODIES),
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "limits",
            name: "f_ana_whom_limits",
            columns: &[
                ("ana_col_whom_body", Q::Real),
                ("ana_col_whom_warm", Q::Temperature),
                ("ana_col_whom_limit", Q::Temperature),
                ("ana_col_whom_reserve", Q::TemperatureDifference),
                ("ana_col_whom_share", Q::Real),
                ("ana_col_whom_first", Q::Real),
                ("ana_col_whom_by", Q::TemperatureDifference),
                ("ana_col_whom_second", Q::Real),
                ("ana_col_whom_by_second", Q::TemperatureDifference),
            ],
            of_steps: false,
        },
        TableForm {
            id: "whom",
            name: "f_ana_whom_table",
            columns: &[
                ("ana_col_whom_place", Q::Real),
                ("ana_col_whom_heat", Q::Real),
                // K/W
                ("ana_col_whom_per_watt", Q::Real),
                ("ana_col_whom_power", Q::Power),
                ("ana_col_whom_by", Q::TemperatureDifference),
            ],
            of_steps: false,
        },
    ],
    charts: &[],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "highest",
            "ana_whom_highest",
            "Highest Temperature",
            Q::Temperature,
        ),
        // Percent of what its limit leaves over the air.
        told(
            "share",
            "ana_whom_share",
            "Largest Share of a Limit",
            Q::Real,
        ),
        told(
            "reserve",
            "ana_whom_reserve",
            "Least Reserve",
            Q::TemperatureDifference,
        ),
        // K/W
        told(
            "strongest",
            "ana_whom_strongest",
            "Most Warmth for Each Watt",
            Q::Real,
        ),
    ],
    fields: &[Shown::Temperature],
    step: None,
};
