// SPDX-License-Identifier: AGPL-3.0-or-later
//! Random Fatigue study in the window: command, words, help and icon.

use super::compute;
use crate::analysis::RANDOM_LIFE;
use crate::engines::Engine;
use crate::forms::{study_with, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &RANDOM_LIFE,
    engine: Engine::Solutions(compute),
    entries: None,
    create: |_| study_with(&RANDOM_LIFE, "band", DIRLIK),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_random_life", CASE)],
};

/// The place of the choice a new study starts with; a file that says nothing
/// means the first one.
const DIRLIK: f64 = 2.0;

/// A random course, and a crack.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.04, 0.4),
            (0.12, 0.2),
            (0.2, 0.52),
            (0.28, 0.3),
            (0.36, 0.44),
            (0.46, 0.1),
            (0.56, 0.6),
            (0.64, 0.32),
            (0.72, 0.46),
            (0.82, 0.18),
            (0.94, 0.4),
        ],
    ),
    Stroke::Line(Plain, &[(0.06, 0.74), (0.94, 0.74)]),
    Stroke::Line(
        Accent,
        &[(0.5, 0.74), (0.46, 0.82), (0.54, 0.88), (0.5, 0.96)],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_random_life", "Random Fatigue", ""),
    (
        "prompt_ana_case_random_life",
        "Choose the random vibration and type how long it goes on, then OK",
        "",
    ),
    (
        "map_ask_random_life",
        "How long does it stand the random vibration?",
        "",
    ),
    ("ana_feed_random_stress", "Random stresses", ""),
    ("f_ana_feed_random_stress", "Stresses of", ""),
    ("ana_feed_swung_stress", "Swinging stresses", ""),
    ("f_ana_feed_swung_stress", "Swinging, stresses of", ""),
    (
        "ana_missing_random_stress",
        "a Random Vibration or a Harmonic Response study",
        "",
    ),
    ("f_ana_random_hours", "It goes on for, h", ""),
    ("f_ana_random_band", "Cycles", ""),
    (
        "ana_band_wide",
        "As of a narrow band, less where it is wide",
        "",
    ),
    ("ana_band_narrow", "As of a narrow band (safe side)", ""),
    ("ana_band_dirlik", "Of the band as it is (Dirlik)", ""),
    (
        "f_ana_random_highest",
        "Peaks up to, times the rms value",
        "",
    ),
    ("ana_field_random_used", "Share of the life used", ""),
    ("ana_field_random_hours", "Life, h", ""),
    ("ana_field_random_pace", "Stress cycles, 1/s", ""),
    (
        "ana_field_random_regular",
        "Regularity (1: narrow band)",
        "",
    ),
    ("ana_field_random_middle", "Spread of the cycles", ""),
    ("ana_field_swept_3", "Cycles of a run, slope 3", ""),
    ("ana_field_swept_4", "Cycles of a run, slope 4", ""),
    ("ana_field_swept_6", "Cycles of a run, slope 6", ""),
    ("ana_field_swept_9", "Cycles of a run, slope 9", ""),
    ("ana_field_swept_14", "Cycles of a run, slope 14", ""),
    ("ana_random_sine", "Swinging stress there", ""),
    ("ana_random_used", "Share of the life used", ""),
    ("ana_random_hours", "Life at the weakest place, h", ""),
    ("ana_random_pace", "Stress cycles there, 1/s", ""),
    ("ana_random_rms", "Rms stress there", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-cmd-analysis/src/forms/random_life/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/random_life/swung.rs",
    "crates/kangal-fatigue/src/random.rs",
    "crates/kangal-fatigue/src/bands.rs",
    "docs/design/fatigue.md",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_random_life",
    summary: en("Adds a case that says how long a part lasts under a random vibration, a steady swing, or both."),
    when: en("After a Random Vibration study: three times its stress below the strength says that the part does not break at once, not that it lasts."),
    steps: &[
        en("Compute the Random Vibration study, the Harmonic Response study, or both. The material needs an S-N curve."),
        en("Click Random Fatigue, choose them, type how long it goes on and click OK, then Compute."),
        en("Results shows the share of the life used and the hours at every place, and names the weakest one."),
    ],
    inputs: &[
        en("It goes on for: the hours of the test or of the service."),
        en("Cycles: of the band as it is, after Dirlik, is right for most vibrations; as of a narrow band takes every swing as large as its envelope, with or without less damage where several natural motions swing together. With a sine beside it the random part always counts as a narrow band."),
        en("Swinging, stresses of: a Harmonic Response study, alone or as a sine in the random vibration. With a rate in octaves a minute its frequency runs up and down all the time, else it stays where the part moves most."),
        en("Peaks up to: higher peaks are not counted. 5 leaves out next to nothing; many shaking tests cut at 3."),
    ],
    creates: en("Random Fatigue.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("A shaking a tenth stronger shortens the life by a third to a half. A stress that is there all the time, as of a tightened bolt, is not counted: it shortens the life. The S-N curve counts as the material has it: for a rough surface or a high reliability give the material a lower one."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, RANDOM_LIFE); forms::random_life -> kangal_fatigue::random_damage", FILES, "Analysis::studies (analysis::Study)"),
}];
