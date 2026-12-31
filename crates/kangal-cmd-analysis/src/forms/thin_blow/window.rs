// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin Part Blow study in the window: its command, words, help and icon.

use super::BlowEngine;
use crate::analysis::THIN_BLOW;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &THIN_BLOW,
    engine: Engine::Own(&BlowEngine),
    entries: Some(super::entries),
    create: |_| study(&THIN_BLOW),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_thin_blow", CASE)],
};

/// A wall that folds under a block.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.18, 0.3), (0.82, 0.3), (0.82, 0.42), (0.18, 0.42)],
    ),
    Stroke::Arrow(Accent, (0.5, 0.04), (0.5, 0.28)),
    Stroke::Line(
        Accent,
        &[
            (0.5, 0.42),
            (0.68, 0.5),
            (0.34, 0.6),
            (0.6, 0.7),
            (0.5, 0.78),
            (0.5, 0.92),
        ],
    ),
    Stroke::Line(Plain, &[(0.18, 0.92), (0.82, 0.92)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_thin_blow", "Thin Part Blow", ""),
    (
        "prompt_ana_case_thin_blow",
        "Say what the thin parts meet, how fast and which way, then OK",
        "",
    ),
    (
        "map_ask_thin_blow",
        "How does a part of thin walls fold when it is struck, and how much energy does it take up?",
        "",
    ),
    ("f_ana_tblow_hits", "The blow", ""),
    ("f_ana_tblow_bodies", "Bodies", ""),
    (
        "ana_tblow_wall",
        "The parts fly against a hard flat wall",
        "",
    ),
    (
        "ana_tblow_block",
        "A rigid flat block strikes the parts",
        "",
    ),
    ("f_ana_tblow_mass", "Mass of the block", ""),
    ("f_ana_tblow_speed", "Speed", ""),
    ("f_ana_tblow_x", "Way along X", ""),
    ("f_ana_tblow_y", "Way along Y", ""),
    ("f_ana_tblow_z", "Way along Z", ""),
    ("f_ana_tblow_time", "Follow for", ""),
    ("f_ana_tblow_friction", "Friction", ""),
    ("f_ana_tblow_pictures", "Moments kept", ""),
    ("f_ana_tblow_moments", "Moments", ""),
    ("f_ana_tblow_force", "Force over the time", ""),
    (
        "f_ana_tblow_over_way",
        "Force over the way of the block",
        "",
    ),
    ("f_ana_tblow_energy", "Where the energy is", ""),
    ("ana_axis_tblow_force", "Force", ""),
    ("ana_axis_tblow_way", "Way of the block", ""),
    ("ana_axis_tblow_energy", "Energy", ""),
    ("ana_tblow_largest_force", "Largest force", ""),
    (
        "ana_tblow_mean_force",
        "Mean force over the way of the block",
        "",
    ),
    (
        "ana_tblow_taken",
        "Energy taken up by yielding and friction",
        "",
    ),
    ("ana_tblow_way", "Way of the block", ""),
    ("ana_tblow_off", "Energy missing or too much, %", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/thin_blow.rs",
    "crates/kangal-cmd-analysis/src/forms/thin_blow/mod.rs",
    "crates/kangal-analysis/src/thin/blow/mod.rs",
    "crates/kangal-impact/src/walls.rs",
    "crates/kangal-impact/src/bars.rs",
    "crates/kangal-sheet/src/lib.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_thin_blow",
    summary: en("Adds a case in which parts of thin walls fly against a hard wall, or are struck by a rigid block, and follows how they fold."),
    when: en("For crash boxes, tubes, covers and sheet metal that are to take up a blow: how deep they are pressed in, with what force, and how much energy they take. Braces and ropes go along as such. Thick bodies may stand beside them; alone they belong into an Impact study."),
    steps: &[
        en("Click Thin Part Blow, choose whether the parts fly or are struck, type the speed and the way, then click OK."),
        en("When a block strikes, hold the faces the parts stand on with a restraint. Parts that fly are free."),
        en("Click Compute, then play the moments in Results and read the charts of the force and of the energy."),
    ],
    inputs: &[
        en("The blow: the parts fly against a flat wall without end that stands just in front of them; or a rigid flat block, wider than the parts, strikes them. The block goes along its way only: it does not tilt or slide aside."),
        en("Bodies: choose one in the list and say what it is taken as. Thin walls is usual. A long thin body is a bar: its line with its section, which bends, twists and yields. A rope only pulls. A flange or a foot that is not thin is taken as the solid it is, with elements of its own. A small solid element makes the time go in shorter steps, so give thick bodies a coarse mesh."),
        en("Mass of the block, with its speed: the energy it brings."),
        en("Way along X, Y, Z: the direction of what flies; its length does not matter."),
        en("Follow for: how long the blow is watched. A tube of steel takes some thousandths of a second to fold. The time in the computation goes in steps as long as a wave needs through the smallest triangle, so half the element size costs about eight times the time."),
        en("Walls yield: follows the stress-strain curve of the material at several places through the thickness (5 is usual, 3 to 9). Off: they spring back wholly, whatever the stress."),
        en("Friction: between the parts, on themselves, and on what they hit."),
        en("Moments kept: the pictures you can play; the charts have 400 points in any case."),
        en("The size of the elements comes from Mesh. A fold needs six or more across it; the walls are divided into triangles."),
    ],
    creates: en("Thin Part Blow.n with its restraints, solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The walls touch each other and themselves without being asked, at their thickness. Trust the result by the energy that is missing or too much: above 1 % with care, above 5 % take smaller elements. A tube that is even all around folds later and harder than a real one, which is never quite even. Walls do not tear, and that metal is stronger when strained fast is left out, which is said. Bonded parts are computed together, and the joints hold: welds do not break here. Bars touch what is in their way as if they were round, with their points; two bars go through each other, and so do walls that hit a bar between its points. The end of a bar on a wall or a solid hangs on one triangle, so the stress right there is not to be read. Contacts, bolts and springs, supports that give way or move, plies and rubber are refused, and loads beside the blow are not taken."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, THIN_BLOW); forms::thin_blow -> kangal_analysis::thin::compute_thin_blow -> kangal_impact::run", FILES, "Analysis::studies (analysis::Study)"),
}];
