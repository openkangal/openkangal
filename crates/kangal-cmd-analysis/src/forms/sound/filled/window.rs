// SPDX-License-Identifier: AGPL-3.0-or-later
//! Filled Part study in the window: its command, words, help and icon.

use super::FilledPartEngine;
use crate::analysis::FILLED_PART;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &FILLED_PART,
    engine: Engine::Mesh(&FilledPartEngine),
    entries: None,
    create: |_| study(&FILLED_PART),
    // Room Opening is made by the Room Resonances study.
    loads: &[],
    group: "tb_ana_sound",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_filled_part", CASE)],
};

/// A pot with a liquid whose surface swings.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[(0.14, 0.12), (0.14, 0.88), (0.86, 0.88), (0.86, 0.12)],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.14, 0.4),
            (0.26, 0.32),
            (0.38, 0.32),
            (0.5, 0.4),
            (0.62, 0.48),
            (0.74, 0.48),
            (0.86, 0.4),
        ],
    ),
    Stroke::Dot(Accent, (0.34, 0.62), 0.03),
    Stroke::Dot(Accent, (0.58, 0.7), 0.03),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_filled_part", "Filled Part", ""),
    (
        "prompt_ana_case_filled_part",
        "Say what the part holds and how full it is, then OK",
        "",
    ),
    (
        "map_ask_filled_part",
        "At which frequencies does a tank swing with what it holds?",
        "",
    ),
    ("f_ana_filled_fill", "The part is", ""),
    ("ana_filled_full", "full", ""),
    ("ana_filled_level", "filled up to a level", ""),
    ("f_ana_filled_up", "Up is", ""),
    ("f_ana_filled_level", "Level", ""),
    ("f_ana_filled_surface", "The free surface", ""),
    ("ana_filled_still", "has no pressure", ""),
    ("ana_filled_sloshes", "sloshes under its weight", ""),
    ("f_ana_filled_modes", "Motions, the lowest", ""),
    ("f_ana_filled_table", "Motions", ""),
    ("ana_col_in_part", "Energy in the part, %", ""),
    ("ana_col_who_swings", "Mostly swings", ""),
    ("ana_filled_lowest", "Lowest frequency, filled", ""),
    ("ana_filled_lowest_empty", "Lowest frequency, empty", ""),
    ("ana_filled_frequencies", "Frequencies, filled", ""),
    ("ana_filled_mass", "Mass of the filling", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/sound/filled.rs",
    "crates/kangal-cmd-analysis/src/forms/sound/filled/mod.rs",
    "crates/kangal-analysis/src/structure/filled.rs",
    "crates/kangal-sound/src/together/mod.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_filled_part",
    summary: en("Adds a case that finds the natural frequencies of a part together with the air or liquid it holds."),
    when: en("For tanks, pots, pipes and housings: a liquid makes the walls heavy and lowers their frequencies; closed-in air makes thin walls stiffer."),
    steps: &[
        en("Click Filled Part, say what the part holds and how full it is, and click OK."),
        en("Hold the part with restraints. Name every hole of the space inside with Room Opening: open, or closed by a lid."),
        en("Click Compute, then Results: a click on a row of the table shows that motion."),
    ],
    inputs: &[
        en("Under the loads of: a Static study whose loads act all the time, such as the pressure of the filling on the walls; tension makes them stiffer."),
        en("The sound runs through: what the part holds, water at the start."),
        en("The part is full, or filled up to a level along X, Y or Z of the part. The gas above a liquid is left out."),
        en("The free surface: without pressure, which is right for the walls; or sloshing under its weight, which adds the slow waves of the surface to the list."),
        en("Motions, the lowest: how many are looked for."),
        en("Element size: of the filling; that of the part comes from its mesh."),
    ],
    creates: en("Filled Part.n with its restraints, solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The lowest frequency of the empty part is given beside. Mostly swings says whether a motion is one of the walls or one of the filling. The pressure is shown on the walls inside: cut the part open to see it."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, FILLED_PART); forms::sound::filled -> kangal_analysis::structure::compute_filled_modes_on", FILES, "Analysis::studies (analysis::Study)"),
}];
