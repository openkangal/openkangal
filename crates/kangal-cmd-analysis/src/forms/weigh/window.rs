// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weigh Changes in the window: its command, words, help and icon.

use super::compute;
use crate::analysis::WEIGH;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &WEIGH,
    engine: Engine::Solutions(compute),
    entries: None,
    create: |_| study(&WEIGH),
    loads: &[],
    group: "tb_ana_shape",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_weigh", CASE)],
};

/// A beam on its stand with something on each side.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.5, 0.15), (0.5, 0.88)]),
    Stroke::Line(Plain, &[(0.28, 0.88), (0.72, 0.88)]),
    Stroke::Line(Plain, &[(0.12, 0.3), (0.88, 0.2)]),
    Stroke::Arrow(Accent, (0.16, 0.32), (0.16, 0.66)),
    Stroke::Arrow(Accent, (0.84, 0.6), (0.84, 0.24)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_weigh", "Weigh Changes", ""),
    (
        "prompt_ana_case_weigh",
        "Choose two to four computed adjoints, then OK",
        "",
    ),
    (
        "map_ask_weigh_changes",
        "Which dimension helps one result and harms another?",
        "",
    ),
    ("ana_feed_weighed_1", "First adjoint", ""),
    ("ana_feed_weighed_2", "Second adjoint", ""),
    ("ana_feed_weighed_3", "Third adjoint", ""),
    ("ana_feed_weighed_4", "Fourth adjoint", ""),
    ("f_ana_feed_weighed_1", "First", ""),
    ("f_ana_feed_weighed_2", "Second", ""),
    ("f_ana_feed_weighed_3", "Third", ""),
    ("f_ana_feed_weighed_4", "Fourth", ""),
    ("ana_missing_weighed", "two adjoints to weigh", ""),
    ("f_ana_weight_1", "Weight of the first", ""),
    ("f_ana_weight_2", "Weight of the second", ""),
    ("f_ana_weight_3", "Weight of the third", ""),
    ("f_ana_weight_4", "Weight of the fourth", ""),
    ("f_ana_weigh_together", "All Results Together", ""),
    ("f_ana_weigh_each", "Each Result", ""),
    ("ana_col_weigh_larger_helps", "Larger helps", ""),
    ("ana_col_weigh_larger_harms", "Larger harms", ""),
    (
        "ana_col_weigh_sum",
        "Weighted, to the worse with 1 % more (%)",
        "",
    ),
    ("ana_col_weigh_all", "The way that helps all (%)", ""),
    ("ana_col_weigh_result", "Result of", ""),
    ("ana_col_weigh_change", "Change with 1 % more (%)", ""),
    ("ana_col_weigh_is", "That is", ""),
    ("ana_weigh_common", "Left for all at once (%)", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/weigh.rs",
    "crates/kangal-cmd-analysis/src/forms/weigh/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/weigh/common.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_weigh",
    summary: en("Sets up to four adjoints side by side: which dimension helps one result and harms another, and which way improves all of them."),
    when: en("When a part must be light and strong, or must bear several load cases: one adjoint alone says how to improve one result and not what that costs."),
    steps: &[
        en("Make an Adjoint for each result or load case, say in it whether the result should become smaller or larger, and compute them."),
        en("Click Weigh Changes, choose the adjoints and click OK, or draw the wires on the study map."),
        en("Click Compute and read the two tables in Results."),
    ],
    inputs: &[
        en("First to Fourth: computed adjoints with a table of parameters."),
        en("Weight: how much each result counts in the weighted sum. The way that helps all does not depend on it."),
    ],
    creates: en("Weigh Changes.n with its solution; one undo step. The part does not change."),
    shortcuts: NONE,
    tips: en("When nothing is left for all at once the design is a real trade: one result only gains by what another loses. To go the way to its end under limits use Goal Search with Take Steps. A parameter that is 0 now has no percent and is left out."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, WEIGH); forms::weigh reads the tables of ADJOINT", FILES, "Analysis::studies (analysis::Study)"),
}];
