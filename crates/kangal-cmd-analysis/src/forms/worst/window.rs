// SPDX-License-Identifier: AGPL-3.0-or-later
//! Worst Case study in the window: command, words, help and icon.

use super::compute;
use crate::analysis::WORST;
use crate::commands::analysis_combine::CombinedCase;
use crate::engines::Engine;
use crate::forms::Window;
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &WORST,
    engine: Engine::Solutions(compute),
    entries: None,
    create: |_| Box::new(CombinedCase::worst()),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_worst", CASE)],
};

/// Two courses, and the higher of them at every place.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.9), (0.92, 0.9)]),
    Stroke::Line(Plain, &[(0.08, 0.28), (0.5, 0.56), (0.92, 0.84)]),
    Stroke::Line(Plain, &[(0.08, 0.84), (0.5, 0.56), (0.92, 0.28)]),
    Stroke::Line(Accent, &[(0.08, 0.18), (0.5, 0.46), (0.92, 0.18)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_worst", "Worst Case", ""),
    (
        "prompt_ana_case_worst",
        "Choose the cases to look at; a factor of 0 leaves one out",
        "",
    ),
    (
        "map_ask_worst",
        "Which of the loads is the worst, and where?",
        "",
    ),
    (
        "ana_field_worst_stress",
        "Largest von Mises stress of all cases",
        "",
    ),
    (
        "ana_field_worst_pull",
        "Largest principal stress of all cases",
        "",
    ),
    (
        "ana_field_worst_push",
        "Largest pressing stress of all cases",
        "",
    ),
    (
        "ana_field_worst_moved",
        "Largest displacement of all cases",
        "",
    ),
    (
        "ana_field_rules_stress",
        "Case with the largest von Mises stress",
        "",
    ),
    (
        "ana_field_rules_pull",
        "Case with the largest principal stress",
        "",
    ),
    (
        "ana_field_rules_push",
        "Case with the largest pressing stress",
        "",
    ),
    (
        "ana_field_rules_moved",
        "Case with the largest displacement",
        "",
    ),
    ("ana_worst_stress", "Largest von Mises stress", ""),
    ("ana_worst_pull", "Largest principal stress", ""),
    ("ana_worst_push", "Largest pressing stress", ""),
    ("ana_worst_moved", "Largest displacement", ""),
    ("f_ana_worst_table", "Cases", ""),
    ("ana_col_worst_case", "Case", ""),
    ("ana_col_worst_stress", "Von Mises stress", ""),
    ("ana_col_worst_pull", "Principal stress", ""),
    ("ana_col_worst_push", "Pressing stress", ""),
    ("ana_col_worst_moved", "Displacement", ""),
    (
        "ana_col_worst_share",
        "Rules the stress at, % of the nodes",
        "",
    ),
];

const FILES: &[&str] = &[
    "crates/kangal-cmd-analysis/src/forms/worst/mod.rs",
    "crates/kangal-cmd-analysis/src/commands/analysis_combine.rs",
    "docs/design/worst-case.md",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_worst",
    summary: en("Shows at every place the largest stress and displacement of several cases, and which case it comes from."),
    when: en("When a part has to stand several loads, one after the other: it is as strong as its worst case allows, and that can be another one at every place."),
    steps: &[
        en("Compute the cases on one mesh. Loads that act together are a Load Combination, which can go in here."),
        en("Click Worst Case. All cases are taken once; click one and type another factor, or 0 to leave it out. Click OK, then Compute."),
        en("Results colours the largest values, or the number of the case that rules each place. The table lists the numbers."),
    ],
    inputs: &[
        en("Cases: the ones with stresses on the same mesh. Of a course the last step counts."),
        en("Factor of the chosen case: a safety on its load, for example 1.5; negative turns the load round."),
    ],
    creates: en("Worst Case.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The largest values belong to different cases, so they balance no load and cannot go into another study. A case that rules nowhere is named: it can be left out."),
    dev: dev("commands::analysis_combine::CombinedCase; forms::worst", FILES, "Study::inputs (analysis::Input)"),
}];
