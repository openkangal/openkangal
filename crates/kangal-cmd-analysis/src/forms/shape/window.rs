// SPDX-License-Identifier: AGPL-3.0-or-later
//! Optimise Shape in the window: its commands, words, help and icons.

use super::ShapeEngine;
use crate::analysis::SHAPE;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &SHAPE,
    engine: Engine::Mesh(&ShapeEngine),
    entries: None,
    create: |_| study(&SHAPE),
    loads: &[|_| load(SHAPE.loads[0])],
    group: "tb_ana_shape",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_shape", CASE), ("ana_keep_material", KEEP)],
};

/// A block, and the truss that is left of it.
const CASE: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.1, 0.2), (0.9, 0.2), (0.9, 0.8), (0.1, 0.8)]),
    Stroke::Line(Accent, &[(0.1, 0.25), (0.5, 0.3), (0.85, 0.5)]),
    Stroke::Line(Accent, &[(0.1, 0.75), (0.5, 0.7), (0.85, 0.5)]),
    Stroke::Line(Accent, &[(0.12, 0.27), (0.5, 0.7)]),
    Stroke::Line(Accent, &[(0.12, 0.73), (0.5, 0.3)]),
];

/// A bore with the ring that stays around it.
const KEEP: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.18),
    Stroke::Circle(Accent, (0.5, 0.5), 0.36),
    Stroke::Dot(Accent, (0.5, 0.5), 0.04),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_shape", "Optimise Shape", ""),
    (
        "prompt_ana_case_shape",
        "Say how much material may stay or what the shape must bear, then OK",
        "",
    ),
    (
        "map_ask_optimise_shape",
        "Where does the material have to be, and where can it go?",
        "",
    ),
    ("tb_ana_shape", "SHAPE", ""),
    ("ana_keep_material", "Keep Material", ""),
    (
        "err_ana_no_shape_case",
        "Add an Optimise Shape or Optimise Heat Path case first",
        "",
    ),
    (
        "ana_missing_shape_load",
        "a load, a Carried Mass or Keep Material",
        "",
    ),
    ("f_ana_shape_keep_depth", "Depth that stays", ""),
    ("f_ana_shape_goal", "Wanted", ""),
    (
        "ana_shape_stiffest",
        "As stiff as possible with so much material",
        "",
    ),
    (
        "ana_shape_lightest_soft",
        "As light as possible, only so much softer",
        "",
    ),
    (
        "ana_shape_lightest_stress",
        "As light as possible up to a stress (slow, less sure)",
        "",
    ),
    (
        "ana_shape_highest_tone",
        "Lowest natural frequencies as high as possible with so much material",
        "",
    ),
    ("f_ana_shape_volume", "Material left (%)", ""),
    (
        "f_ana_shape_times",
        "At most so many times as soft as the full body",
        "",
    ),
    ("f_ana_shape_stress", "Largest stress", ""),
    ("f_ana_shape_cases", "Loads", ""),
    ("ana_shape_together", "All act at once", ""),
    (
        "ana_shape_sum",
        "One at a time, good for all on the whole",
        "",
    ),
    ("ana_shape_worst", "One at a time, good for the worst", ""),
    (
        "f_ana_shape_depth",
        "Kept under loads and supports (0: a layer of voxels)",
        "",
    ),
    (
        "f_ana_shape_voxel",
        "Voxel (0: from the size of the body)",
        "",
    ),
    (
        "f_ana_shape_member",
        "Thinnest member (0: three voxels)",
        "",
    ),
    ("f_ana_shape_widest", "Greatest thickness (0: any)", ""),
    ("f_ana_shape_copies", "Copies", ""),
    ("ana_shape_copies_none", "None", ""),
    ("ana_shape_copies_along", "Alike, one after the other", ""),
    ("ana_shape_copies_about", "Alike, about the middle", ""),
    ("f_ana_shape_copies_axis", "Copies go along or about", ""),
    ("ana_shape_axis_x", "X", ""),
    ("ana_shape_axis_y", "Y", ""),
    ("ana_shape_axis_z", "Z", ""),
    ("f_ana_shape_copies_count", "Number of copies", ""),
    ("f_ana_shape_folded", "Each copy alike on both sides", ""),
    ("f_ana_shape_same_x", "Alike on both sides along X", ""),
    ("f_ana_shape_same_y", "Alike on both sides along Y", ""),
    ("f_ana_shape_same_z", "Alike on both sides along Z", ""),
    ("f_ana_shape_process", "Made by", ""),
    ("ana_shape_any", "Any way", ""),
    ("ana_shape_printed", "Printing without supports", ""),
    ("ana_shape_one_tool", "Casting, one tool", ""),
    (
        "ana_shape_two_tools",
        "Casting, two tools from the middle",
        "",
    ),
    ("ana_shape_extruded", "Extruding", ""),
    ("ana_shape_milled", "Milling", ""),
    ("f_ana_shape_tools", "Milled from", ""),
    ("ana_shape_tools_ends", "Both ends", ""),
    ("ana_shape_tools_four", "4 sides around", ""),
    ("ana_shape_tools_eight", "8 sides around", ""),
    ("ana_shape_tools_all", "All six sides", ""),
    ("f_ana_shape_along", "Along", ""),
    ("ana_shape_plus_x", "+X", ""),
    ("ana_shape_minus_x", "-X", ""),
    ("ana_shape_plus_y", "+Y", ""),
    ("ana_shape_minus_y", "-Y", ""),
    ("ana_shape_plus_z", "+Z", ""),
    ("ana_shape_minus_z", "-Z", ""),
    ("f_ana_shape_rounds", "Most rounds", ""),
    ("f_ana_shape_smooth", "Smoothing (voxels)", ""),
    ("ana_shape_mass", "Mass", ""),
    ("ana_shape_filled", "Material left (%)", ""),
    ("ana_shape_softer", "Times as soft as the full body", ""),
    ("ana_shape_lowest_tone", "Lowest frequency", ""),
    (
        "ana_shape_full_tone",
        "Lowest frequency of the full body",
        "",
    ),
    ("ana_shape_rounds_run", "Rounds computed", ""),
    ("ana_shape_voxel_used", "Voxel used", ""),
    ("ana_shape_step", "Number", ""),
    ("f_ana_shape_table", "Under each load", ""),
    ("ana_col_shape_load", "Load", ""),
    ("ana_col_shape_full", "Work, full body", ""),
    ("ana_col_shape_voxels", "Work, voxels", ""),
    ("ana_col_shape_body", "Work, smooth body", ""),
    ("ana_col_shape_stress", "Largest stress", ""),
    ("f_ana_shape_tones", "Natural frequencies", ""),
    ("ana_col_shape_tone", "Number", ""),
    ("ana_col_shape_tone_full", "Full body", ""),
    ("ana_col_shape_tone_voxels", "Voxels", ""),
    ("ana_col_shape_tone_body", "Smooth body", ""),
    ("f_ana_shape_chart", "Round by round", ""),
    ("ana_axis_shape_round", "Round", ""),
    ("ana_axis_shape_part", "%", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/shape.rs",
    "crates/kangal-cmd-analysis/src/forms/shape/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/shape/made.rs",
    "crates/kangal-generate/src/space.rs",
    "crates/kangal-topology/src/optimise.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_shape",
        summary: en("Adds a case that takes away the material of a body that its loads do not need."),
        when: en("For brackets, arms and mounts that are to be light and stiff, printed or cast: start from a simple block that fills the room there is, and let the loads say where it stays."),
        steps: &[
            en("Draw the room the part may take, with its bores and mating faces, and give it a material."),
            en("Click Optimise Shape, say what is wanted, and click OK."),
            en("Hold it and load it as in a static case; Acceleration and Rotation pull at its own mass and at a Carried Mass. Material stays at these faces; Keep Material marks others."),
            en("Click Compute, look at the shape in Results, then click Shape into Part."),
        ],
        inputs: &[
            en("Wanted: the stiffest shape with a part of the material; or the lightest one that is only so many times as soft as the full body; or the lightest one up to a stress, which takes all rounds and may not settle; or the one whose lowest natural frequencies are highest, with a part of the material. That one needs a Carried Mass or Keep Material, and loads do not count in it."),
            en("Loads: all at once, or one at a time when they do not come together. One at a time each counts the same, whatever its size."),
            en("Kept under loads and supports: how deep material stays there."),
            en("Voxel: the body is computed on cubes of this side; 0 takes about 60 000 of them. Half the side takes some ten times as long."),
            en("Thinnest member: nothing thinner than this is left, neither walls nor gaps."),
            en("Greatest thickness: no ball larger than this fits into a member, for castings that must cool evenly; at least twice the thinnest member and five voxels. Beside the outside of the body a member counts as ending there, so do not use it on half a part cut at its plane of symmetry."),
            en("Alike on both sides along X, Y, Z: mirrored about the middle of the body."),
            en("Copies: so many equal pieces one after the other along an axis, or about an axis through the middle of the body, each mirrored in itself when asked. Along an axis the voxels are made to fit the pieces."),
            en("Made by, Along: printing builds up along the direction and leaves nothing hanging over more than 45 degrees; a casting tool leaves along it and finds no undercut; an extruded shape is the same all along it; milling leaves no hollow that a straight tool cannot reach from the sides named. How long and how thick the tool is does not count."),
            en("Most rounds: it stops earlier when the shape no longer changes."),
            en("Smoothing: how far the steps of the voxels are evened out."),
        ],
        creates: en("Optimise Shape.n with its restraints, loads, solution and sensors; one undo step. The part does not change."),
        shortcuts: NONE,
        tips: en("Work is force times the way it goes: twice the work is twice as soft. The size of the mesh of the case only says how finely the loads are spread. Faces can be held along X, Y and Z only. When the part is loaded by its own mass, or must not be thick, less material than allowed can be best; that is told. Alone, its own mass would leave no part at all: load a face too, or keep some material. Stresses are rough: compute the finished part in a static case."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, SHAPE); forms::shape -> kangal_topology::optimise, kangal_generate::surface", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_keep_material",
        summary: en("Marks faces at which an Optimise Shape case leaves the material."),
        when: en("For flanges, sealing faces and bores that nothing loads or holds in the case but that the part needs."),
        steps: &[en("Click the faces, type how deep the material stays, and click OK.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: where it stays."),
            en("Depth that stays: measured from the faces into the body, at least a layer of voxels."),
        ],
        creates: en("Keep Material.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Faces with loads and supports are kept without it. To leave a place free of material, cut it out of the body."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
