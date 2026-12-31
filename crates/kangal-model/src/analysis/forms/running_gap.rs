// SPDX-License-Identifier: AGPL-3.0-or-later
//! Running Gap study: the gap between a part that turns and one that stands still
//! over a run from cold to hot (docs/design/running-gap.md).

use super::turning_axis::{AT_X, AT_Y, AT_Z, AXIS};
use super::{always, ChartForm, FieldForm, FieldId, LoadForm, Moves, RowsForm, Setting, Settings};
use super::{Line, StudyForm, Symbol, TableForm, Takes, Watched, PLAIN};
use crate::analysis::course_feeds::COURSE_FEED;
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice, TEMPERATURE};
use crate::analysis::kinds::{gives_temperature, Family, Held, Kind, Shows};
use crate::analysis::{FacesNeeded, Load, Restraint, SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "running_gap";
const TURNING_ID: &str = "gap_turning";

/// The gap at the nodes on both sides of it.
pub static GAP: FieldForm = FieldForm {
    id: "running_gap",
    name: "ana_field_running_gap",
    quantity: Q::Length,
    is_size: false,
    is_directed: false,
    small_is_bad: true,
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

fn follows(s: &Settings) -> bool {
    s.is_on("over_time")
}

/// The side that turns, and how it runs.
static TURNING: LoadForm = LoadForm {
    id: TURNING_ID,
    base: "Turning Side",
    command: "ana_gap_turning",
    faces: FacesNeeded::Some,
    settings: &[
        AXIS,
        AT_X,
        AT_Y,
        AT_Z,
        Setting {
            id: "over_time",
            key: "f_ana_wall_over_time",
            takes: Takes::Switch(false),
            when: always,
        },
        Setting {
            when: |s| !follows(s),
            ..number(
                "speed",
                "f_ana_gap_speed",
                Q::AngularVelocity,
                [3000.0, -1e6, 1e6],
            )
        },
    ],
    idle_without: &["speed"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_gap_case",
};

static STANDING: LoadForm = LoadForm {
    id: "gap_standing",
    base: "Standing Side",
    command: "ana_gap_standing",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_gap_case",
};

/// Bodies that turn with the turning side and have no face at the gap.
static ALONG: LoadForm = LoadForm {
    id: "gap_along",
    base: "Turns Along",
    command: "ana_gap_along",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_gap_case",
};

/// The speed over time.
fn speeds(rows: &[Vec<f64>]) -> Vec<Line> {
    vec![(String::new(), rows.iter().map(|r| [r[0], r[1]]).collect())]
}

/// A running schedule: s, 1/min, and the part of the other loads that acts.
pub(super) static ROWS: &[RowsForm] = &[RowsForm {
    of: TURNING_ID,
    key: "f_ana_gap_rows",
    columns: 3,
    when: follows,
    holds: |r| r[0] >= 0.0 && r[2] >= 0.0,
    rising: true,
    least: 1,
    axes: ["ana_axis_time", "ana_axis_turns"],
    lines: speeds,
}];

pub static RUNNING_GAP: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Running Gap",
        family: Family::Structure,
        question: "map_ask_running_gap",
        command: "ana_case_running_gap",
        prompt: "prompt_ana_case_running_gap",
        held: Held::Must,
        restraints: Restraint::holds_both_ways,
        // The turning is that of the turning side alone.
        loads: Some(|l| {
            l.is_of_structure() && !matches!(l, Load::Rotation { .. } | Load::Temperature(_))
        }),
        needs_load: Some((|l| l.is_form(TURNING_ID), "ana_missing_gap_turning")),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |_| Some(Needs::of(Needing::Frequency)),
        feeds: &[
            COURSE_FEED,
            Feed {
                what: TEMPERATURE,
                name: "ana_feed_run_warmth",
                row: "f_ana_feed_run_warmth",
                needed: None,
                from: |s| gives_temperature(s.kind),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Whole,
            },
        ],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "smallest")),
            SensorKind::Form(Watched::new(ID, "smallest_at")),
            SensorKind::Form(Watched::new(ID, "last")),
            SensorKind::MaxVonMises,
        ],
        first_sensors: 2,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "moments",
            key: "f_ana_gap_moments",
            takes: Takes::Count {
                usual: 20,
                least: 2,
                most: 200,
            },
            when: always,
        },
        number(
            "drawn_at",
            "f_ana_gap_drawn_at",
            Q::Temperature,
            [293.15, 1.0, 3000.0],
        ),
        number("off", "f_ana_gap_off", Q::Length, [0.0, 0.0, 1e3]),
        number("wanted", "f_ana_gap_wanted", Q::Length, [0.0, 0.0, 1e3]),
    ],
    list: None,
    joints: false,
    loads: &[&TURNING, &STANDING, &ALONG],
    fields: &[&GAP],
    tables: &[TableForm {
        id: "moments",
        name: "f_ana_gap_table",
        columns: &[
            ("ana_col_gap_time", Q::Time),
            ("ana_col_speed", Q::AngularVelocity),
            ("ana_col_gap_least", Q::Length),
            ("ana_col_gap_turning", Q::Length),
            ("ana_col_gap_standing", Q::Length),
            ("ana_col_gap_stress", Q::Pressure),
        ],
        of_steps: true,
    }],
    charts: &[
        ChartForm {
            id: "gap",
            name: "f_ana_gap_chart",
            x: ("ana_axis_gap_time", Q::Time),
            y: ("ana_axis_gap", Q::Length),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "growth",
            name: "f_ana_gap_growth",
            x: ("ana_axis_gap_time", Q::Time),
            y: ("ana_axis_gap_growth", Q::Length),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Loaded,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("smallest", "ana_gap_smallest", "Smallest Gap", Q::Length),
        told(
            "smallest_at",
            "ana_gap_when",
            "Time of Smallest Gap",
            Q::Time,
        ),
        told("drawn", "ana_gap_drawn", "Gap as Drawn", Q::Length),
        told("last", "ana_gap_last", "Gap at the End", Q::Length),
        told("closes", "ana_gap_closes", "Closing of the Gap", Q::Length),
        told(
            "max_von_mises",
            "ana_max_von_mises",
            "Largest von Mises",
            Q::Pressure,
        ),
        told(
            "max_displacement",
            "ana_max_displacement",
            "Largest Displacement",
            Q::Length,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&GAP)),
        Shown::Displacement,
        Shown::VonMises,
    ],
    step: Some(("ana_col_gap_time", Q::Time)),
};
