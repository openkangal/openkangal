// SPDX-License-Identifier: AGPL-3.0-or-later
//! Improve Shape in the window: its command, words, help and icon.

use super::ImproveEngine;
use crate::analysis::IMPROVE;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &IMPROVE,
    engine: Engine::Mesh(&ImproveEngine),
    entries: None,
    create: |_| study(&IMPROVE),
    loads: &[],
    group: "tb_ana_shape",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_improve", CASE)],
};

/// A straight beam and the waist it gets.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.08, 0.2),
            (0.92, 0.2),
            (0.92, 0.8),
            (0.08, 0.8),
            (0.08, 0.2),
        ],
    ),
    Stroke::Line(
        Accent,
        &[(0.08, 0.2), (0.3, 0.3), (0.55, 0.38), (0.92, 0.42)],
    ),
    Stroke::Arrow(Accent, (0.7, 0.2), (0.7, 0.38)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_improve", "Improve Shape", ""),
    (
        "prompt_ana_case_improve",
        "Say which result is to become better and how far the faces may go, then OK",
        "",
    ),
    (
        "map_ask_improve_shape",
        "How must these faces run so that the part is stiffer, less stressed or lighter?",
        "",
    ),
    ("f_ana_improve_result", "Result", ""),
    ("f_ana_improve_aim", "Wanted", ""),
    (
        "ana_improve_smaller",
        "The result smaller, within a mass",
        "",
    ),
    (
        "ana_improve_lighter",
        "The part lighter, within a result",
        "",
    ),
    ("f_ana_improve_volume", "Mass at most (% of now)", ""),
    (
        "f_ana_improve_most",
        "Result at most (MPa, N mm or mm; 0: as now)",
        "",
    ),
    ("f_ana_improve_wall", "Least wall and gap", ""),
    (
        "f_ana_improve_radius",
        "Smooth over (0: from the elements)",
        "",
    ),
    (
        "f_ana_improve_voxel",
        "Voxel for the part (0: from the size of the body)",
        "",
    ),
    ("f_ana_improve_rounds", "Steps, at most", ""),
    ("ana_improve_after", "Result after", ""),
    ("ana_improve_before", "Result before", ""),
    ("f_ana_improve_chart", "Step by step", ""),
    ("ana_axis_improve_round", "Step", ""),
    ("ana_axis_improve_part", "Part of the beginning (%)", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/improve.rs",
    "crates/kangal-cmd-analysis/src/forms/improve/mod.rs",
    "crates/kangal-analysis/src/adjoint/reshape.rs",
    "crates/kangal-analysis/src/adjoint/reshape/course.rs",
    "crates/kangal-analysis/src/adjoint/reshape/surface.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_improve",
    summary: en("Adds a case that moves chosen faces of a body step by step until a result is better: less stress, stiffer, or lighter at the same result."),
    when: en("When a part has faces that need not be flat or round, and no dimension describes how they should run. With dimensions use Goal Search with Take Steps instead."),
    steps: &[
        en("Click Improve Shape, choose the result and what is wanted, say how far the faces may go, and click OK."),
        en("Hold the body and load it on faces as in a static case."),
        en("Click Moving Faces and choose the faces that may change."),
        en("Click Compute, look at the curve of the steps in Results, then click Shape into Part."),
    ],
    inputs: &[
        en("Result: the largest stress, the compliance (small for a stiff part) or the largest displacement."),
        en("Wanted: the result as small as it gets with at most so much of the mass there is now; or the least mass with the result at most as given, 0 for what it is now."),
        en("Farthest outwards, inwards: outwards adds material, inwards takes it away. 0 leaves one of them out."),
        en("Least wall and gap: no wall gets thinner and no gap narrower than this, measured square to the faces. A wall that is thinner already only grows."),
        en("Smooth over: each place moves by a mean over this distance, so that no mesh shows and no dent is narrower."),
        en("Voxel for the part: the movement goes into the part on cubes of this side. The computation itself is on the mesh."),
        en("Steps, at most: each is a full computation; one that is not better is taken back and tried shorter. A stress takes 30 to 40 of them, as the place where it is largest moves along the faces."),
    ],
    creates: en("Improve Shape.n with its restraints, loads, solution and sensors; one undo step. The part does not change until Shape into Part, which adds one feature that can be edited, switched off or deleted."),
    shortcuts: NONE,
    tips: en("All other faces stay exact, and so does everything that is held or loaded. The mesh goes along with the faces and is not made anew: for a large change put the shape into the part and start again from there. It finds the nearest best shape, not the best of all; Optimise Shape finds where material should be at all."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, IMPROVE); forms::improve -> kangal_analysis::adjoint::reshape", FILES, "Analysis::studies (analysis::Study)"),
}];
