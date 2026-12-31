// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fibres in Resin in the window: its commands, words, help and icons.

use super::MixtureEngine;
use crate::analysis::MIXTURE;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &MIXTURE,
    engine: Engine::Own(&MixtureEngine),
    entries: None,
    create: |_| study(&MIXTURE),
    loads: &[|_| load(MIXTURE.loads[0])],
    group: "tb_ana_mixture",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_mixture", CASE), ("ana_mixture_layers", LAYERS)],
};

/// Short fibres in a block.
const CASE: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.1, 0.16), (0.9, 0.16), (0.9, 0.84), (0.1, 0.84)]),
    Stroke::Line(Accent, &[(0.2, 0.32), (0.5, 0.28)]),
    Stroke::Line(Accent, &[(0.56, 0.36), (0.82, 0.3)]),
    Stroke::Line(Accent, &[(0.18, 0.54), (0.44, 0.5)]),
    Stroke::Line(Accent, &[(0.5, 0.56), (0.8, 0.52)]),
    Stroke::Line(Accent, &[(0.3, 0.74), (0.62, 0.7)]),
];

/// A wall with other fibres in its middle.
const LAYERS: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.08, 0.14), (0.92, 0.14), (0.92, 0.86), (0.08, 0.86)],
    ),
    Stroke::Line(Plain, &[(0.08, 0.36), (0.92, 0.36)]),
    Stroke::Line(Plain, &[(0.08, 0.64), (0.92, 0.64)]),
    Stroke::Line(Accent, &[(0.18, 0.25), (0.82, 0.25)]),
    Stroke::Line(Accent, &[(0.18, 0.75), (0.82, 0.75)]),
    Stroke::Line(Accent, &[(0.3, 0.44), (0.3, 0.56)]),
    Stroke::Line(Accent, &[(0.5, 0.44), (0.5, 0.56)]),
    Stroke::Line(Accent, &[(0.7, 0.44), (0.7, 0.56)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("tb_ana_mixture", "FIBRES IN RESIN", ""),
    ("ana_case_mixture", "Fibres in Resin", ""),
    (
        "prompt_ana_case_mixture",
        "Say what lies in the resin and how much of it, then OK",
        "",
    ),
    (
        "map_ask_mixture",
        "What are the constants of a filled plastic, a ply, a cloth or a metal of grains?",
        "",
    ),
    ("ana_mixture_layers", "Fibre Layers", ""),
    (
        "err_ana_no_mixture",
        "Fibre Layers belong to a Fibres in Resin case: insert one first",
        "",
    ),
    ("f_ana_mixture_what", "What it is", ""),
    ("ana_mixture_fibres", "Fibres or balls in resin", ""),
    ("ana_mixture_cloth", "Cloth in resin", ""),
    ("ana_mixture_grains", "Metal of grains", ""),
    ("ana_mixture_tests", "Fibre from tests of a ply", ""),
    ("f_ana_mixture_share_by", "Share of fibre", ""),
    ("ana_mixture_by_volume", "By volume", ""),
    ("ana_mixture_by_mass", "By mass", ""),
    ("f_ana_mixture_share", "So much is fibre, %", ""),
    ("f_ana_mixture_long", "Length of the fibres", ""),
    ("ana_mixture_short", "Short", ""),
    ("ana_mixture_endless", "Endless", ""),
    (
        "f_ana_mixture_slender",
        "Length over diameter (1: balls)",
        "",
    ),
    ("f_ana_mixture_lie", "They lie", ""),
    ("ana_mixture_one_way", "All along X", ""),
    ("ana_mixture_every_way", "Every way", ""),
    ("ana_mixture_table", "By parts along X, Y and Z", ""),
    ("f_ana_mixture_lie_x", "Along X, %", ""),
    ("f_ana_mixture_lie_y", "Along Y, % (the rest along Z)", ""),
    ("f_ana_mixture_in_bundle", "Fibre in a bundle, %", ""),
    ("f_ana_mixture_warp", "Of the fibre in the warp, %", ""),
    (
        "f_ana_mixture_wave",
        "Height of a thread's wave over its length (0: straight)",
        "",
    ),
    (
        "f_ana_mixture_closed",
        "Right angle of the threads closed by",
        "",
    ),
    ("f_ana_mixture_fibre", "Fibre", ""),
    ("ana_mixture_glass", "E glass", ""),
    ("ana_mixture_carbon", "Carbon, standard", ""),
    ("ana_mixture_typed", "Typed", ""),
    ("f_ana_mixture_young_1", "E along the fibre", ""),
    ("f_ana_mixture_young_2", "E across it", ""),
    (
        "f_ana_mixture_poisson",
        "Poisson's ratio, along and across",
        "",
    ),
    ("f_ana_mixture_shear_12", "G along it", ""),
    ("f_ana_mixture_shear_23", "G across it", ""),
    ("f_ana_mixture_density", "Density of the fibre", ""),
    ("f_ana_mixture_growth_1", "Expansion along it, 1e-6/K", ""),
    ("f_ana_mixture_growth_2", "Expansion across it, 1e-6/K", ""),
    (
        "f_ana_mixture_conductivity_1",
        "Conductivity along it, W/(m K)",
        "",
    ),
    (
        "f_ana_mixture_conductivity_2",
        "Conductivity across it, W/(m K)",
        "",
    ),
    ("f_ana_mixture_ply_1", "Ply: E along the fibres", ""),
    ("f_ana_mixture_ply_2", "Ply: E across them", ""),
    ("f_ana_mixture_ply_poisson", "Ply: Poisson's ratio 12", ""),
    ("f_ana_mixture_ply_12", "Ply: G 12", ""),
    ("f_ana_mixture_ply_23", "Ply: G 23", ""),
    ("f_ana_mixture_constants", "Constants", ""),
    ("ana_col_mixture_line", "Taken as", ""),
    ("f_ana_mixture_found", "Fibre found", ""),
    ("ana_col_mixture_value", "Value", ""),
    ("ana_col_mixture_of_fibre", "Of the fibre", ""),
    ("ana_col_mixture_moves", "Moves for 1 % in a test, %", ""),
    ("ana_mixture_share", "Fibre by volume, %", ""),
    ("ana_mixture_bow_x", "Bow along X on 100 mm", ""),
    ("ana_mixture_bow_y", "Bow along Y on 100 mm", ""),
    ("ana_mixture_shrinks_x", "Wall shrinks along X, %", ""),
    ("ana_mixture_shrinks_y", "Wall shrinks along Y, %", ""),
    ("f_ana_mixture_thick", "Thickness of the wall", ""),
    ("f_ana_mixture_cooled", "Cooled by", ""),
    (
        "f_ana_mixture_layers_rows",
        "Part of the thickness, fibres along X %, along Y %",
        "",
    ),
    ("ana_axis_mixture_through", "Through the wall", ""),
    ("ana_axis_mixture_lie", "Fibres, %", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/mixture.rs",
    "crates/kangal-cmd-analysis/src/forms/mixture/mod.rs",
    "crates/kangal-mixture/src/lib.rs",
    "docs/design/mixtures.md",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_mixture",
        summary: en("Adds a case that finds stiffness, expansion and conductivity of a filled plastic, a ply, a cloth in resin or a metal of grains, by formula."),
        when: en("When a data sheet gives one stiffness for a plastic with fibres, which is far stiffer along them than across; or when only fibre and resin of a ply are known."),
        steps: &[
            en("Analyse a part whose material is the resin. Its shape does not count."),
            en("Click Fibres in Resin, choose what it is, type the share of fibre and click OK."),
            en("Click Compute, then read the constants in Results."),
            en("Material from Cell puts them into the library as a material with directions."),
        ],
        inputs: &[
            en("What it is: fibres or balls, a cloth, a metal of grains whose crystal is the material of the part, or tests of a ply from which the fibre is found back."),
            en("Share of fibre: by volume or by mass. 30 % by mass of glass in polyamide is only about 16 % by volume."),
            en("Length over diameter: that in the finished part; moulding breaks fibres. 1 gives balls."),
            en("They lie: all along X, every way, or by the parts along X, Y and Z, as a table of directions gives them."),
            en("Cloth: how much of a bundle is fibre, how much of the fibre lies in the warp, how high a thread waves over the length of a wave, and by how much the right angle between the threads has closed on a bent shape."),
            en("Fibre: E glass, a standard carbon fibre, or typed values. Of the carbon the expansion is not given, so none is told."),
        ],
        creates: en("Fibres in Resin.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Fibre Layers says what the wall of a moulded part does when it cools. Strength cannot be told from fibre and resin."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, MIXTURE); forms::mixture -> kangal_mixture::{Inclusions, Lying, Cloth, grains, fibre_of}", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_mixture_layers",
        summary: en("Types how the fibres lie in each layer of a moulded wall, to see how it shrinks and bows when it cools."),
        when: en("When a moulded part with fibres warps: at the skins the fibres lie along the flow, in the middle across it."),
        steps: &[
            en("Click Fibre Layers, type a row for each layer from the lower side up, the thickness and by how much it cools, and click OK."),
            en("Compute the case: the shrinkage along X and Y and the bow on 100 mm stand in Results."),
        ],
        inputs: &[
            en("Case: which Fibres in Resin it goes into; asked for only when there are several."),
            en("Table: the part of the thickness in any measure, then how many per cent of the fibres lie along X and along Y; the rest lies through the wall."),
            en("Thickness of the wall, and by how much it cools after it has set."),
        ],
        creates: en("Fibre Layers.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("A wall whose layers are alike on both sides of its middle stays flat. The mould holds the part while it sets, which makes the real bow smaller."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); forms::mixture::layers -> kangal_composite::Laminate", FILES, "Study::loads (Load::Form), Item::rows"),
    },
];
