// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks over Time: signals, controllers, machines and heat drawn as blocks
//! and wires (docs/design/block-diagrams.md). What is drawn is
//! `Study::diagram`; the settings say how long it runs and how finely.

use super::{always, ChartForm, Setting, StudyForm, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "blocks";

static GIVES: Gives = Gives {
    numbers: &[
        told("last", "ana_blk_last", "Last Value", Q::Real),
        told("largest", "ana_blk_largest", "Largest Value", Q::Real),
        told("smallest", "ana_blk_smallest", "Smallest Value", Q::Real),
        told("gain_margin", "ana_blk_gain_margin", "Gain Margin", Q::Real),
        told(
            "phase_margin",
            "ana_blk_phase_margin",
            "Phase Margin",
            Q::Real,
        ),
        told("events", "ana_blk_events", "Events", Q::Real),
        told("ended", "ana_blk_ended", "End of Blocks", Q::Time),
    ],
    fields: &[],
    step: None,
};

const NAME: (&str, Q) = ("ana_blk_col_name", Q::Real);

pub static BLOCKS: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Blocks over Time",
        family: Family::Motion,
        question: "map_ask_blocks",
        command: "ana_case_blocks",
        prompt: "prompt_ana_case_blocks",
        basis: Basis::Numbers,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "last")),
            SensorKind::Form(Watched::new(ID, "largest")),
            SensorKind::Form(Watched::new(ID, "smallest")),
            SensorKind::Form(Watched::new(ID, "gain_margin")),
            SensorKind::Form(Watched::new(ID, "phase_margin")),
        ],
        first_sensors: 0,
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "time",
            key: "f_ana_blk_time",
            takes: Takes::Number {
                quantity: Q::Time,
                usual: 10.0,
                least: 1e-9,
                most: 1e9,
            },
            when: always,
        },
        Setting {
            id: "accuracy",
            key: "f_ana_blk_accuracy",
            takes: Takes::Choice {
                ids: &["usual", "quick", "fine"],
                keys: &["ana_blk_usual", "ana_blk_quick", "ana_blk_fine"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "longest",
            key: "f_ana_blk_longest",
            takes: Takes::Number {
                quantity: Q::Time,
                usual: 0.0,
                least: 0.0,
                most: 1e9,
            },
            when: always,
        },
    ],
    loads: &[],
    tables: &[
        TableForm {
            id: "lines",
            name: "ana_blk_table_lines",
            columns: &[
                NAME,
                ("ana_blk_last", Q::Real),
                ("ana_blk_smallest", Q::Real),
                ("ana_blk_largest", Q::Real),
                ("ana_blk_col_mean", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "events",
            name: "ana_blk_events",
            columns: &[
                ("ana_blk_col_time", Q::Time),
                ("ana_blk_col_block", Q::Real),
                ("ana_blk_col_what", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "margins",
            name: "ana_blk_table_margins",
            columns: &[
                NAME,
                ("ana_blk_gain_margin", Q::Real),
                ("ana_blk_col_gain_at", Q::Real),
                ("ana_blk_phase_margin", Q::Real),
                ("ana_blk_col_phase_at", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "found",
            name: "ana_blk_table_found",
            columns: &[
                NAME,
                ("ana_blk_col_number", Q::Real),
                ("ana_blk_axis_value", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "course",
            name: "ana_blk_chart_course",
            x: ("ana_blk_col_time", Q::Time),
            y: ("ana_blk_axis_value", Q::Real),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "gain",
            name: "ana_blk_chart_gain",
            x: ("ana_blk_axis_turns", Q::Real),
            y: ("ana_blk_axis_gain", Q::Real),
            logarithmic: [true, true],
        },
        ChartForm {
            id: "phase",
            name: "ana_blk_chart_phase",
            x: ("ana_blk_axis_turns", Q::Real),
            y: ("ana_blk_axis_phase", Q::Real),
            logarithmic: [true, false],
        },
        ChartForm {
            id: "found",
            name: "ana_blk_chart_found",
            x: ("ana_blk_col_time", Q::Time),
            y: ("ana_blk_axis_value", Q::Real),
            logarithmic: [false, false],
        },
    ],
    list: None,
    joints: false,
    fields: &[],
    moves: super::Moves::Loaded,
    sized: false,
};
