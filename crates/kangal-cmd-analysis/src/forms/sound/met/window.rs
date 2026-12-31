// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound on a Body study in the window: its command, words, icon and help.

use super::OnBodyEngine;
use crate::analysis::SOUND_ON_BODY;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &SOUND_ON_BODY,
    engine: Engine::Own(&OnBodyEngine),
    create: |_| study(&SOUND_ON_BODY),
    // Microphone is made by the Room Sound study.
    loads: &[],
    entries: None,
    group: "tb_ana_sound",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_sound_on_body", CASE)],
};

/// Waves that run at a ball.
const CASE: &[Stroke] = &[
    Stroke::Circle(Plain, (0.72, 0.5), 0.18),
    Stroke::Line(Accent, &[(0.12, 0.15), (0.12, 0.85)]),
    Stroke::Line(Accent, &[(0.24, 0.15), (0.24, 0.85)]),
    Stroke::Line(Accent, &[(0.36, 0.15), (0.36, 0.85)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_sound_on_body", "Sound on a Body", ""),
    (
        "prompt_ana_case_sound_on_body",
        "Say which way the sound comes and which frequencies you ask for, then OK",
        "",
    ),
    (
        "map_ask_sound_on_body",
        "How loud does sound from outside get on a part?",
        "",
    ),
    ("f_ana_met_way", "The sound runs", ""),
    ("ana_met_x", "along X", ""),
    ("ana_met_x_back", "against X", ""),
    ("ana_met_y", "along Y", ""),
    ("ana_met_y_back", "against Y", ""),
    ("ana_met_z", "along Z", ""),
    ("ana_met_z_back", "against Z", ""),
    ("ana_met_all", "from all sides alike", ""),
    ("f_ana_met_steps", "On the skin", ""),
    ("f_ana_met_chart", "Skin over the frequency", ""),
    ("ana_col_gain", "Highest above the wave alone", ""),
    ("ana_met_most_gain", "Most above the wave alone", ""),
    ("ana_met_most_gain_at", "Most above it at", ""),
    ("ana_met_alone", "The wave alone", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/sound/met.rs",
    "crates/kangal-cmd-analysis/src/forms/sound/met/mod.rs",
    "crates/kangal-sound/src/radiation/incoming.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_sound_on_body",
    summary: en("Adds a case that finds the sound pressure on a hard part in the open when sound from far away meets it."),
    when: en("For the housing of a microphone or a sensor, or a part in a loud place: where the sound gathers and where the part shades it."),
    steps: &[
        en("Click Sound on a Body, say which way the sound runs, how strong it is and which frequencies you ask for, and click OK."),
        en("Put a Microphone beside the part where you want to know the level."),
        en("Click Compute, then Results for the pictures of the skin and the curves."),
    ],
    inputs: &[
        en("What is around the part: air, water or another gas or liquid."),
        en("The way the sound runs, or from all sides alike: at least 60 waves that have nothing to do with each other, whose energies add up."),
        en("Pressure of the wave: without the part, peak."),
        en("Lowest and highest frequency, and how many. Each takes a solution of its own."),
        en("Element size of the skin; 0: by the shortest wave, up to about 3000 triangles."),
    ],
    creates: en("Sound on a Body.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("A large flat face towards the sound doubles its pressure, which is 6 dB; long waves run round the part as if it were not there. No material is needed: the part is hard."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, SOUND_ON_BODY); forms::sound::met -> kangal_sound::radiation::Thrown", FILES, "Analysis::studies (analysis::Study)"),
}];
