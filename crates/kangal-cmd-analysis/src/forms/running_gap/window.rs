// SPDX-License-Identifier: AGPL-3.0-or-later
//! Running Gap study in the window: its commands, words and icons.

use super::help::HELP;
use super::GapEngine;
use crate::analysis::RUNNING_GAP;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &RUNNING_GAP,
    engine: Engine::Mesh(&GapEngine),
    entries: None,
    create: |_| study(&RUNNING_GAP),
    loads: &[
        |_| load(RUNNING_GAP.loads[0]),
        |_| load(RUNNING_GAP.loads[1]),
        |_| load(RUNNING_GAP.loads[2]),
    ],
    group: "tb_ana_running_gap",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_running_gap", CASE),
        ("ana_gap_turning", TURNING),
        ("ana_gap_standing", STANDING),
        ("ana_gap_along", ALONG),
    ],
};

/// A wheel in its housing with the gap marked.
const CASE: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.42),
    Stroke::Circle(Plain, (0.5, 0.5), 0.26),
    Stroke::Dot(Plain, (0.5, 0.5), 0.05),
    Stroke::Arrow(Accent, (0.62, 0.38), (0.69, 0.31)),
    Stroke::Arrow(Accent, (0.88, 0.12), (0.81, 0.19)),
];

/// The wheel, and the way it turns.
const TURNING: &[Stroke] = &[
    Stroke::Circle(Accent, (0.5, 0.5), 0.24),
    Stroke::Dot(Plain, (0.5, 0.5), 0.05),
    Stroke::Line(Plain, &[(0.14, 0.3), (0.26, 0.17), (0.42, 0.1)]),
    Stroke::Arrow(Plain, (0.42, 0.1), (0.64, 0.11)),
];

/// The housing around it.
const STANDING: &[Stroke] = &[
    Stroke::Circle(Accent, (0.5, 0.5), 0.36),
    Stroke::Circle(Plain, (0.5, 0.5), 0.22),
    Stroke::Line(Plain, &[(0.1, 0.92), (0.9, 0.92)]),
];

/// A wheel and a second one on the same shaft.
const ALONG: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.2, 0.2), (0.34, 0.2), (0.34, 0.8), (0.2, 0.8)]),
    Stroke::Line(Plain, &[(0.06, 0.5), (0.94, 0.5)]),
    Stroke::Closed(
        Accent,
        &[(0.62, 0.32), (0.74, 0.32), (0.74, 0.68), (0.62, 0.68)],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_running_gap", "Running Gap", ""),
    (
        "prompt_ana_case_running_gap",
        "Choose the study of heat of the run and how much gap has to stay, then OK",
        "",
    ),
    (
        "map_ask_running_gap",
        "Does a turning part rub on its housing on the way from cold to hot?",
        "",
    ),
    ("tb_ana_running_gap", "RUNNING GAP", ""),
    ("ana_gap_turning", "Turning Side", ""),
    ("ana_gap_standing", "Standing Side", ""),
    ("ana_gap_along", "Turns Along", ""),
    (
        "ana_missing_gap_turning",
        "the faces that turn at the gap (Turning Side)",
        "",
    ),
    ("err_ana_no_gap_case", "Add a Running Gap study first", ""),
    ("ana_feed_run_warmth", "Temperatures of the run", ""),
    ("f_ana_feed_run_warmth", "Warmed as in", ""),
    ("f_ana_gap_moments", "Moments looked at", ""),
    ("f_ana_gap_drawn_at", "Drawn as it is at", ""),
    (
        "f_ana_gap_off",
        "The turning side runs out of the middle by",
        "",
    ),
    ("f_ana_gap_wanted", "Gap that has to stay", ""),
    ("f_ana_gap_speed", "Speed", ""),
    (
        "f_ana_gap_rows",
        "Table: time s, speed 1/min, times the other loads act",
        "",
    ),
    ("ana_gap_smallest", "Smallest gap", ""),
    ("ana_gap_when", "It is smallest at", ""),
    ("ana_gap_drawn", "Gap as drawn", ""),
    ("ana_gap_last", "Gap at the end", ""),
    ("ana_gap_closes", "The gap closes by", ""),
    ("ana_field_running_gap", "Gap", ""),
    ("f_ana_gap_table", "The run", ""),
    ("ana_col_gap_time", "Time", ""),
    ("ana_col_gap_least", "Smallest gap", ""),
    ("ana_col_gap_turning", "Closed by the turning side", ""),
    ("ana_col_gap_standing", "Closed by the standing side", ""),
    ("ana_col_gap_stress", "Largest von Mises", ""),
    ("f_ana_gap_chart", "Gap over time", ""),
    (
        "f_ana_gap_growth",
        "What closes it, at its tightest place",
        "",
    ),
    ("ana_axis_gap_time", "Time", ""),
    ("ana_axis_gap", "Smallest gap", ""),
    ("ana_axis_gap_growth", "Closes the gap by", ""),
];
