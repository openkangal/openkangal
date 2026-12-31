// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound Through a Panel study in the window: its command, words, icon and help.

use super::ThroughEngine;
use crate::analysis::SOUND_THROUGH;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &SOUND_THROUGH,
    engine: Engine::Own(&ThroughEngine),
    create: |_| study(&SOUND_THROUGH),
    loads: &[],
    entries: None,
    group: "tb_ana_sound",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_sound_through", CASE)],
};

/// A strong wave before a panel, a weak one behind it.
const CASE: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.46, 0.1), (0.56, 0.1), (0.56, 0.9), (0.46, 0.9)]),
    Stroke::Line(Accent, &[(0.12, 0.2), (0.18, 0.5), (0.12, 0.8)]),
    Stroke::Line(Accent, &[(0.27, 0.2), (0.33, 0.5), (0.27, 0.8)]),
    Stroke::Arrow(Accent, (0.64, 0.5), (0.9, 0.5)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_sound_through", "Sound Through a Panel", ""),
    (
        "prompt_ana_case_sound_through",
        "Give the panel and how the sound meets it, then OK",
        "",
    ),
    (
        "map_ask_sound_through",
        "How much sound does a wall or a window keep back?",
        "",
    ),
    ("f_ana_panel_thickness", "Thickness of the panel", ""),
    ("f_ana_panel_density", "Density of the panel", ""),
    ("f_ana_panel_limp", "It is limp, as a mat or a curtain", ""),
    ("f_ana_panel_young", "Young's modulus", ""),
    ("f_ana_panel_poisson", "Poisson's ratio", ""),
    ("f_ana_panel_loss", "Loss factor of the panel", ""),
    ("f_ana_panel_double", "A second panel behind it", ""),
    ("f_ana_panel_gap", "Space between the two", ""),
    (
        "f_ana_panel_second_thickness",
        "Thickness of the second",
        "",
    ),
    ("f_ana_panel_second_density", "Density of the second", ""),
    ("f_ana_panel_comes", "The sound comes", ""),
    ("ana_panel_square", "square on", ""),
    ("ana_panel_slanted", "under an angle", ""),
    (
        "ana_panel_most_sides",
        "from all sides up to 78\u{b0}, as in a room",
        "",
    ),
    ("ana_panel_all_sides", "from all sides alike", ""),
    ("f_ana_panel_angle", "Angle from square on", ""),
    ("f_ana_panel_bands", "In thirds of an octave", ""),
    (
        "f_ana_panel_chart",
        "Sound kept back over the frequency",
        "",
    ),
    ("ana_col_kept_back", "Sound kept back", ""),
    ("ana_panel_rated", "Rated sound reduction, Rw", ""),
    ("ana_panel_critical", "Critical frequency of the panel", ""),
    (
        "ana_panel_rings",
        "The panels swing against each other at",
        "",
    ),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/sound/panel.rs",
    "crates/kangal-cmd-analysis/src/forms/sound/panel/mod.rs",
    "crates/kangal-sound/src/panel.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_sound_through",
    summary: en("Adds a case that estimates how much sound one or two flat panels keep back, in thirds of an octave and as one rated number."),
    when: en("For the wall of a cabin, a cover, a window: to choose thickness and material, or to see what a second panel brings."),
    steps: &[
        en("Click Sound Through a Panel and give thickness and material of the panel."),
        en("Switch on the second panel if there is one, with the space between them, or say how the sound meets a single one. Click OK."),
        en("Click Compute, then Results."),
    ],
    inputs: &[
        en("What the sound runs through: the same on both sides and between the panels."),
        en("Thickness, density, Young's modulus, Poisson's ratio and loss factor of the panel; a limp one has its mass only. The second panel has the same material but for its density."),
        en("The sound comes: square on, under an angle, or from all sides. From all sides up to 78 degrees comes nearest to what is measured between two rooms."),
    ],
    creates: en("Sound Through a Panel.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The panel is endless and the part's shape does not count. Every band is the mean of its energies. Rw is read from the bands from 100 to 3150 Hz. For two panels the sound comes square on, which is the quietest case."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, SOUND_THROUGH); forms::sound::panel -> kangal_sound::panel::Panel", FILES, "Analysis::studies (analysis::Study)"),
}];
