// SPDX-License-Identifier: AGPL-3.0-or-later
//! Load Scatter study in the window: its command, words, help and icon.

use super::compute;
use crate::analysis::LOAD_SCATTER;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &LOAD_SCATTER,
    engine: Engine::Solutions(compute),
    entries: None,
    create: |_| study(&LOAD_SCATTER),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_load_scatter", CASE)],
};

/// Arrows of several lengths on a part.
const CASE: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.1, 0.66), (0.9, 0.66), (0.9, 0.88), (0.1, 0.88)]),
    Stroke::Arrow(Plain, (0.22, 0.34), (0.22, 0.62)),
    Stroke::Arrow(Accent, (0.41, 0.1), (0.41, 0.62)),
    Stroke::Arrow(Plain, (0.6, 0.24), (0.6, 0.62)),
    Stroke::Arrow(Accent, (0.79, 0.42), (0.79, 0.62)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_load_scatter", "Load Scatter", ""),
    (
        "prompt_ana_case_load_scatter",
        "Choose the cases that act together and how much the load of each scatters",
        "",
    ),
    (
        "map_ask_load_scatter",
        "How much does the stress scatter with the loads, and where?",
        "",
    ),
    ("ana_feed_scattered_1", "First case", ""),
    ("ana_feed_scattered_2", "Second case", ""),
    ("ana_feed_scattered_3", "Third case", ""),
    ("ana_feed_scattered_4", "Fourth case", ""),
    ("f_ana_feed_scattered_1", "First case", ""),
    ("f_ana_feed_scattered_2", "Second case", ""),
    ("f_ana_feed_scattered_3", "Third case", ""),
    ("f_ana_feed_scattered_4", "Fourth case", ""),
    ("ana_missing_scattered", "a case whose load scatters", ""),
    ("f_ana_scattered_1", "Load of the first scatters by (%)", ""),
    (
        "f_ana_scattered_2",
        "Load of the second scatters by (%)",
        "",
    ),
    ("f_ana_scattered_3", "Load of the third scatters by (%)", ""),
    (
        "f_ana_scattered_4",
        "Load of the fourth scatters by (%)",
        "",
    ),
    ("f_ana_scattered_limit", "Limit of the stress (0: none)", ""),
    ("f_ana_scattered_parts", "Parts drawn", ""),
    ("ana_field_scatter_mean", "Mean von Mises stress", ""),
    (
        "ana_field_scatter_spread",
        "Spread of the von Mises stress",
        "",
    ),
    (
        "ana_field_scatter_above",
        "Parts above the limit here (%)",
        "",
    ),
    ("ana_field_scatter_moved", "Mean displacement", ""),
    (
        "ana_field_scatter_moved_spread",
        "Spread of the displacement",
        "",
    ),
    ("ana_scattered_stress", "Largest mean stress", ""),
    ("ana_scattered_spread", "Largest spread of the stress", ""),
    ("ana_scattered_failing", "Parts above the limit (%)", ""),
    ("ana_scattered_moved", "Largest mean displacement", ""),
    ("f_ana_scattered_table", "Cases", ""),
    ("ana_col_scattered_case", "Case", ""),
    ("ana_col_scattered_spread", "Load scatters by (%)", ""),
    ("ana_col_scattered_stress", "Largest stress by itself", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-cmd-analysis/src/forms/load_scatter/mod.rs",
    "crates/kangal-optimize/src/moments.rs",
    "docs/design/load-scatter.md",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_load_scatter",
    summary: en("Shows at every place how much the stress scatters when loads do, and how many parts are above a limit there."),
    when: en("When the loads of a part are not the same from day to day or from part to part, and you want to know where that matters and how often it is too much."),
    steps: &[
        en("Compute a static case for each load that scatters by itself, all on one mesh. Loads that always act at once belong in one case."),
        en("Click Load Scatter, choose up to four of the cases and type how much the load of each scatters, one spread in percent of it."),
        en("Type a limit of the stress when there is one, click OK, then Compute. Results colours the mean, the spread and the share of parts above the limit."),
    ],
    inputs: &[
        en("Cases: static ones, or load combinations, on the same mesh. They act together, each with its own factor about 1, normally spread. 0 %: its load is always the same, as a weight."),
        en("Limit: 0 for none. A part counts as above it when any place of its surface is."),
        en("Parts drawn: 1000 give a spread to within 5 % of itself; small shares need more."),
    ],
    creates: en("Load Scatter.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The stress of a part is the sum of the cases times their factors, so contacts that open and materials that yield are not seen. For dimensions and materials that scatter use Parameter Study. No drawn part above the limit does not mean none: the results say how large the share may still be."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, LOAD_SCATTER); forms::load_scatter -> kangal_optimize::{scatter, Moments}", FILES, "Analysis::studies (analysis::Study)"),
}];
