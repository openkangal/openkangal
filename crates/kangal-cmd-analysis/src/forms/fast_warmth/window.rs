// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fast Warmth study in the window: its command, words, help and icon.

use super::compute;
use crate::analysis::FAST_WARMTH;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &FAST_WARMTH,
    engine: Engine::Solutions(compute),
    entries: None,
    create: |_| study(&FAST_WARMTH),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_fast_warmth", CASE)],
};

/// Pulses of power, and the warmth that follows them.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.08, 0.9),
            (0.2, 0.9),
            (0.2, 0.68),
            (0.42, 0.68),
            (0.42, 0.9),
            (0.62, 0.9),
            (0.62, 0.68),
            (0.84, 0.68),
            (0.84, 0.9),
            (0.94, 0.9),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.08, 0.54),
            (0.2, 0.54),
            (0.28, 0.34),
            (0.42, 0.24),
            (0.5, 0.36),
            (0.62, 0.42),
            (0.7, 0.24),
            (0.84, 0.12),
            (0.94, 0.26),
        ],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_fast_warmth", "Fast Warmth", ""),
    (
        "prompt_ana_case_fast_warmth",
        "Choose the run to learn from and say how the power runs, then OK",
        "",
    ),
    (
        "map_ask_fast_warmth",
        "How warm does a part get under any course of its power, at once?",
        "",
    ),
    ("ana_feed_taught_warmth", "Learns from", ""),
    ("ana_feed_tested_warmth", "Tested with", ""),
    ("f_ana_feed_taught_warmth", "Learns from", ""),
    ("f_ana_feed_tested_warmth", "Tested with", ""),
    (
        "ana_missing_taught_warmth",
        "a study of heat over time to learn from",
        "",
    ),
    ("f_ana_fast_power", "Power", ""),
    ("ana_fast_on", "On all the time", ""),
    ("ana_fast_pulses", "On and off again and again", ""),
    ("ana_fast_table", "Follows a table", ""),
    ("f_ana_fast_times", "Times the power of that run", ""),
    ("f_ana_fast_for", "On for", ""),
    ("f_ana_fast_pause", "Off for", ""),
    ("f_ana_fast_length", "How long (0: as that run)", ""),
    ("f_ana_fast_wished", "Error allowed (% of the rise)", ""),
    ("f_ana_fast_moments", "Moments in the pictures", ""),
    ("f_ana_course_power", "Power over time", ""),
    ("f_ana_course_power_chart", "Power over the time", ""),
    ("f_ana_course_power_from", "Power over time from", ""),
    ("f_ana_fast_network", "Resistances and stores", ""),
    (
        "f_ana_fast_ladder",
        "The same as a ladder, from the heat",
        "",
    ),
    ("ana_col_fast_time", "Time of the term", ""),
    ("ana_col_fast_resistance", "Resistance (K/W)", ""),
    ("ana_col_fast_store", "Store (J/K)", ""),
    ("f_ana_fast_course", "Warmest place", ""),
    ("f_ana_fast_taught", "Computed and foretold", ""),
    ("ana_axis_fast_time", "Time", ""),
    ("ana_axis_fast_warmest", "Temperature", ""),
    ("ana_fast_highest", "Highest temperature", ""),
    ("ana_fast_highest_at", "Reached at", ""),
    ("ana_fast_resistance", "Thermal resistance (K/W)", ""),
    ("ana_fast_learned", "Power it learned from", ""),
    ("ana_fast_slowest", "Slowest time", ""),
    ("ana_fast_error", "Told error (%)", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-cmd-analysis/src/forms/fast_warmth/mod.rs",
    "crates/kangal-fast/src/warmth.rs",
    "docs/design/fast-models.md",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_fast_warmth",
    summary: en("Tells the temperatures of a part for any course of its power at once, learned from one finished run over time."),
    when: en("When the power goes on and off, or follows a table, and computing the heat over time again for every course takes too long."),
    steps: &[
        en("Compute a Heat over Time study with the power switched on at the start and left on until the part has settled. Start it at the temperature around the part, and let it keep 40 moments or more."),
        en("For a test copy that study with half the power, or with a power that changes, and compute it too."),
        en("Click Fast Warmth, choose the run to learn from and the one to test with, say how the power runs, click OK, then Compute."),
        en("Results shows the told error first. Then the warmest place over the time, the temperatures of every place at each moment, and the table of resistances and stores."),
    ],
    inputs: &[
        en("Power: on all the time, pulses, or a table of times and how many times the power of the learned run."),
        en("Tested with: a run with the same cooling. Its heat has to enter at the same places in the same shares."),
        en("Error allowed: in percent of the largest rise. Above it the results say not to use the model."),
    ],
    creates: en("Fast Warmth.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The model holds for the cooling, the materials and the contacts it was taught with. At another flow it is wrong by far, and nothing in it would show that. The rows of the first table are no places in the part: join another body only to the end of the ladder, and only where the heat crosses evenly."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, FAST_WARMTH); forms::fast_warmth -> kangal_fast::Warmth", FILES, "Analysis::studies (analysis::Study), Study::courses"),
}];
