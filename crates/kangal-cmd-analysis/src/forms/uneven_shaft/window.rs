// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shaft Not Round study in the window: its command, words, help and icon.

use super::UnevenEngine;
use crate::analysis::UNEVEN_SHAFT;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &UNEVEN_SHAFT,
    engine: Engine::Mesh(&UnevenEngine),
    entries: None,
    create: |_| study(&UNEVEN_SHAFT),
    // It has none of its own.
    loads: &[],
    group: "tb_ana_unbalance",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_uneven_shaft", CASE)],
};

/// The section of a shaft with two flats, and the way it turns.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[
            (0.24, 0.36),
            (0.76, 0.36),
            (0.84, 0.5),
            (0.76, 0.64),
            (0.24, 0.64),
            (0.16, 0.5),
        ],
    ),
    Stroke::Dot(Plain, (0.5, 0.5), 0.05),
    Stroke::Arrow(Accent, (0.72, 0.14), (0.92, 0.3)),
    Stroke::Arrow(Accent, (0.28, 0.86), (0.08, 0.7)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_uneven_shaft", "Shaft Not Round", ""),
    (
        "prompt_ana_case_uneven_shaft",
        "Say how fast the shaft runs, then OK",
        "",
    ),
    (
        "map_ask_uneven_shaft",
        "Does a shaft with a flat, a keyway or poles run calmly, or does it swing up by itself?",
        "",
    ),
    ("f_ana_ush_running", "Running speed", ""),
    ("f_ana_ush_most", "Computed up to", ""),
    ("f_ana_ush_steps", "Speeds computed", ""),
    ("f_ana_ush_pull", "Pull across the shaft (0: upright)", ""),
    (
        "ana_ush_running_growth",
        "Growth at the running speed, 1/s",
        "",
    ),
    ("ana_ush_band_from", "Swings up by itself from", ""),
    ("ana_ush_band_to", "to", ""),
    (
        "ana_ush_running_twice",
        "Swing twice a turn when running",
        "",
    ),
    ("ana_ush_running_sag", "Sag when running", ""),
    ("ana_ush_weight_speed", "Its weight shakes it most at", ""),
    (
        "ana_ush_off_round",
        "Stiffer one way than the other, part",
        "",
    ),
    ("f_ana_ush_bands", "Speeds at which it swings up", ""),
    ("ana_col_ush_from", "From", ""),
    ("ana_col_ush_to", "To", ""),
    ("ana_col_ush_doubles", "Doubles in", ""),
    ("ana_col_ush_at", "Fastest at", ""),
    ("ana_axis_ush_speed", "Speed", ""),
    ("ana_axis_ush_twice", "Way", ""),
    ("ana_axis_ush_growth", "Growth, 1/s", ""),
    (
        "f_ana_ush_twice_chart",
        "Under its weight, over the speed",
        "",
    ),
    ("f_ana_ush_growth_chart", "Growth over the speed", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/uneven_shaft.rs",
    "crates/kangal-cmd-analysis/src/forms/uneven_shaft/mod.rs",
    "crates/kangal-cmd-analysis/src/engines/rotor/mod.rs",
    "crates/kangal-analysis/src/structure/rotor.rs",
    "crates/kangal-rotor/src/uneven.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_uneven_shaft",
    summary: en("Adds a case that finds the speeds at which a shaft that is not round swings up by itself, and how its weight shakes it twice a turn."),
    when: en("For shafts with a flat, a deep keyway, a square or two poles. A Rotor Dynamics study takes the mean of both ways to bend and sees nothing of this."),
    steps: &[
        en("Click Shaft Not Round, type the running speed, and click OK."),
        en("Mark the seats with Shaft Bearing and, when they are bodies of their own, the wheels with Wheel."),
        en("Click Compute, then look at the speeds in Results."),
    ],
    inputs: &[
        en("Running speed: the verdict and the numbers are those there."),
        en("Computed up to: the end of the curves; at least the running speed."),
        en("Speeds computed: evenly. The narrow ranges between two critical speeds are looked for besides, so none is missed."),
        en("Pull across the shaft: 9.81 m/s\u{b2} for a shaft that lies; 0 for one that stands upright."),
    ],
    creates: en("Shaft Not Round.n with its restraints, solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("Between its two critical speeds no balancing helps, only damping in the bearings, and much of it. Its weight shakes it near half its critical speed. The bearings must be the same all round. Wheels count as rigid and round."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, UNEVEN_SHAFT); forms::uneven_shaft -> kangal_rotor::UnevenRotor::{bands, growth, sagging}", FILES, "Analysis::studies (analysis::Study)"),
}];
