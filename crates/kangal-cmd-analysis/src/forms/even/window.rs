// SPDX-License-Identifier: AGPL-3.0-or-later
//! Even Out Stress in the window: its commands, words, help and icons.

use super::EvenEngine;
use crate::analysis::EVEN;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &EVEN,
    engine: Engine::Mesh(&EvenEngine),
    entries: None,
    create: |_| study(&EVEN),
    loads: &[|_| load(EVEN.loads[0])],
    group: "tb_ana_even",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_even", CASE), ("ana_moving_faces", MOVING)],
};

/// A step with the line its fillet grows to.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.12), (0.4, 0.12), (0.4, 0.6), (0.92, 0.6)]),
    Stroke::Line(Plain, &[(0.08, 0.9), (0.92, 0.9)]),
    Stroke::Line(
        Accent,
        &[(0.4, 0.28), (0.45, 0.44), (0.56, 0.54), (0.78, 0.6)],
    ),
];

/// A face with a way out and a way in.
const MOVING: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.5, 0.08), (0.5, 0.92)]),
    Stroke::Arrow(Accent, (0.5, 0.35), (0.88, 0.35)),
    Stroke::Arrow(Accent, (0.5, 0.65), (0.12, 0.65)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_even", "Even Out Stress", ""),
    (
        "prompt_ana_case_even",
        "Say what the stress is to become and how far the faces may go, then OK",
        "",
    ),
    (
        "map_ask_even_out_stress",
        "How must a fillet or a hole run so that no stress peak is left?",
        "",
    ),
    ("tb_ana_even", "Moving Faces", ""),
    ("ana_moving_faces", "Moving Faces", ""),
    (
        "err_ana_no_even_case",
        "Add an Even Out Stress or an Improve Shape case first",
        "",
    ),
    ("ana_missing_even_load", "a load on faces", ""),
    ("f_ana_even_aim", "Wanted", ""),
    (
        "ana_even_volume",
        "Even along the faces, with the same material",
        "",
    ),
    (
        "ana_even_stress",
        "At a given stress, with the material that takes",
        "",
    ),
    ("f_ana_even_stress", "Stress along the faces", ""),
    ("f_ana_even_outwards", "Farthest outwards", ""),
    ("f_ana_even_inwards", "Farthest inwards", ""),
    ("f_ana_even_radius", "Least radius (0: two voxels)", ""),
    ("f_ana_even_cases", "Loads", ""),
    ("ana_even_together", "All act at once", ""),
    ("ana_even_each", "One at a time, the largest counts", ""),
    (
        "f_ana_even_voxel",
        "Voxel (0: from the size of the body)",
        "",
    ),
    ("f_ana_even_rounds", "Rounds", ""),
    (
        "ana_even_after",
        "Largest stress along the faces, after",
        "",
    ),
    (
        "ana_even_before",
        "Largest stress along the faces, before",
        "",
    ),
    ("ana_even_mean", "Mean stress along the faces, after", ""),
    ("ana_even_moved", "Farthest moved", ""),
    ("ana_even_added", "Material added (%)", ""),
    ("ana_even_mass", "Mass", ""),
    ("ana_even_voxel_used", "Voxel used", ""),
    ("ana_even_step", "Load", ""),
    ("f_ana_even_chart", "Round by round", ""),
    ("ana_axis_even_round", "Round", ""),
    ("ana_axis_even_stress", "Stress along the faces", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/even.rs",
    "crates/kangal-cmd-analysis/src/forms/even/mod.rs",
    "crates/kangal-generate/src/grow.rs",
    "crates/kangal-generate/src/moving.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_even",
        summary: en("Adds a case that moves faces of a body until the stress along them is even: a fillet or a hole without a peak."),
        when: en("When a part cracks or is overloaded at a fillet, a notch or the edge of an opening, and there is a little room around it."),
        steps: &[
            en("Click Even Out Stress, say how far the faces may go, and click OK."),
            en("Hold the body and load it on faces as in a static case."),
            en("Click Moving Faces and choose the fillet, the notch or the wall of the hole."),
            en("Click Compute, look at the curve of the largest stress in Results, then click Shape into Part."),
        ],
        inputs: &[
            en("Wanted: even stress with the volume as it is, or a stress with as much material as that takes."),
            en("Farthest outwards, inwards: outwards adds material, inwards takes it away. 0 leaves one of them out."),
            en("Least radius: the stress is evened over it, and nothing sharper than it comes out."),
            en("Loads: all at once, or one at a time when they do not come together; then the largest stress of all counts at each place."),
            en("Voxel: the body is computed on cubes of this side; it has to be smaller than the way the faces may go. 0 takes about 60 000 of them."),
            en("Rounds: in each the faces go up to half a voxel, less towards the end."),
        ],
        creates: en("Even Out Stress.n with its restraints, loads, solution and sensors; one undo step. The part does not change."),
        shortcuts: NONE,
        tips: en("Faces that go on smoothly from the chosen ones move a little too, so that no step is left. All other faces stay exact, and so does everything that is held or loaded. For a hole that is drilled this makes no sense: the shape that comes out has to be milled, cast or printed. Stresses on voxels are rough: compute the finished part in a static case."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, EVEN); forms::even -> kangal_generate::{MovingSurface, grow}", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_moving_faces",
        summary: en("Says which faces an Even Out Stress or an Improve Shape case may move."),
        when: en("Always once for such a case: at the fillet, the notch or the opening where the stress is highest."),
        steps: &[en("Click the faces and click OK.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: those that may move."),
        ],
        creates: en("Moving Faces.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Leave out what a mating part needs. A face that is held or loaded is refused."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
