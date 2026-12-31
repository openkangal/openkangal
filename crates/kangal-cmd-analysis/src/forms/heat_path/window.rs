// SPDX-License-Identifier: AGPL-3.0-or-later
//! Optimise Heat Path in the window: its command, words, help and icon.

use super::HeatPathEngine;
use crate::analysis::HEAT_PATH;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &HEAT_PATH,
    engine: Engine::Mesh(&HeatPathEngine),
    entries: None,
    create: |_| study(&HEAT_PATH),
    // Keep Material is made by Optimise Shape.
    loads: &[],
    group: "tb_ana_shape",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_heat_path", CASE)],
};

/// A plate, and the branches that gather its heat.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.15, 0.12), (0.88, 0.12), (0.88, 0.88), (0.15, 0.88)],
    ),
    Stroke::Line(Accent, &[(0.15, 0.5), (0.8, 0.5)]),
    Stroke::Line(Accent, &[(0.3, 0.5), (0.5, 0.22), (0.72, 0.2)]),
    Stroke::Line(Accent, &[(0.3, 0.5), (0.5, 0.78), (0.72, 0.8)]),
    Stroke::Line(Accent, &[(0.5, 0.5), (0.76, 0.36)]),
    Stroke::Line(Accent, &[(0.5, 0.5), (0.76, 0.64)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_heat_path", "Optimise Heat Path", ""),
    (
        "prompt_ana_case_heat_path",
        "Say how much of the material may stay to lead the heat away, then OK",
        "",
    ),
    (
        "map_ask_heat_path",
        "Where does the material have to be so that the heat gets out?",
        "",
    ),
    (
        "ana_missing_heat_path_cold",
        "a temperature on the faces the heat leaves by",
        "",
    ),
    ("ana_heat_path_hottest", "Hottest place", ""),
    (
        "ana_heat_path_hottest_full",
        "Hottest place of the full body",
        "",
    ),
    (
        "ana_heat_path_warmer",
        "Times as warm as the full body, where heat comes in",
        "",
    ),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/heat_path.rs",
    "crates/kangal-cmd-analysis/src/forms/heat_path/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/shape/made.rs",
    "crates/kangal-topology/src/heat.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_heat_path",
    summary: en("Adds a case that finds where the material of a body must stay to lead its heat away."),
    when: en("For heat spreaders, cold plates and the inside of a housing: a given amount of a good conductor is to bring heat from where it comes in to faces that are kept cold."),
    steps: &[
        en("Draw the room the conductor may take and give it a material that conducts."),
        en("Click Optimise Heat Path, say how much of the material may stay, and click OK."),
        en("Give the faces the heat leaves by a Fixed Temperature, and add Heat Flow, Heat Flux or a Heat Source."),
        en("Click Compute, look at the shape in Results, then click Shape into Part."),
    ],
    inputs: &[
        en("Material left (%): so much of the room is filled."),
        en("Kept under loads and supports: how deep material stays at the cold and the heated faces."),
        en("Voxel, Thinnest and Greatest thickness, Alike on both sides, Copies, Made by, Along, Most rounds, Smoothing: as in Optimise Shape."),
    ],
    creates: en("Optimise Heat Path.n with its loads, solution and sensors; one undo step. The part does not change."),
    shortcuts: NONE,
    tips: en("What is made least is the mean temperature of the places where heat comes in, each counted by its heat; the hottest single place is told beside it. All cold faces need the same temperature. A Heat Source is spread evenly over the whole room, whatever stays of it. Convection and radiation are not taken: their faces would move with the shape. The steady temperature is looked for, with the conductivity at room temperature. Many trees are nearly as good as the best one, so a small change can give another picture."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, HEAT_PATH); forms::heat_path -> kangal_topology::{heat, optimise}, kangal_generate::surface", FILES, "Analysis::studies (analysis::Study)"),
}];
