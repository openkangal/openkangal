// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cell Constants in the window: its command, words, help and icon.

use super::CellEngine;
use crate::analysis::CELL;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &CELL,
    engine: Engine::Own(&CellEngine),
    entries: None,
    create: |_| study(&CELL),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_cell", CASE)],
};

/// A cell of bars, and the arrows of its axes.
const CASE: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.1, 0.3), (0.6, 0.3), (0.6, 0.8), (0.1, 0.8)]),
    Stroke::Line(Plain, &[(0.1, 0.3), (0.6, 0.8)]),
    Stroke::Line(Plain, &[(0.6, 0.3), (0.1, 0.8)]),
    Stroke::Arrow(Accent, (0.66, 0.55), (0.94, 0.55)),
    Stroke::Arrow(Accent, (0.35, 0.24), (0.35, 0.04)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_cell", "Cell Constants", ""),
    (
        "prompt_ana_case_cell",
        "Choose the cell and how much of it is filled, then OK",
        "",
    ),
    (
        "map_ask_cell",
        "How stiff is a lattice, a honeycomb, a layered or a filled block as one material?",
        "",
    ),
    ("f_ana_cell_kind", "Cell", ""),
    ("ana_cell_honeycomb", "Honeycomb of foil", ""),
    ("ana_cell_body", "Body of the part, repeated", ""),
    ("ana_cell_balls", "Balls laid by chance", ""),
    ("ana_cell_rods", "Rods laid by chance", ""),
    (
        "f_ana_cell_slender",
        "Length of a rod over its diameter",
        "",
    ),
    ("f_ana_cell_lie_x", "Of them along X, %", ""),
    ("f_ana_cell_lie_y", "Along Y, % (the rest along Z)", ""),
    ("f_ana_cell_pieces", "Pieces in a box", ""),
    ("f_ana_cell_seed", "Number of the throw", ""),
    (
        "f_ana_cell_filler_poisson",
        "Its Poisson's ratio (0: as the solid)",
        "",
    ),
    (
        "f_ana_cell_filler_growth",
        "Its expansion, 1e-6/K (0: not known)",
        "",
    ),
    (
        "f_ana_cell_filler_conductivity",
        "Conductivity in the gaps, W/(m K) (0: none known)",
        "",
    ),
    ("f_ana_cell_bands", "Waves that do not pass", ""),
    ("f_ana_cell_side", "Side of a cell", ""),
    ("f_ana_cell_curves", "Curves, from the lowest", ""),
    (
        "f_ana_cell_warmth",
        "Expansion, 1e-6/K, and conductivity, W/(m K)",
        "",
    ),
    ("ana_col_cell_growth_x", "Expansion X, 1e-6/K", ""),
    ("ana_col_cell_growth_y", "Expansion Y, 1e-6/K", ""),
    ("ana_col_cell_growth_z", "Expansion Z, 1e-6/K", ""),
    ("ana_col_cell_conductivity_x", "Conductivity X, W/(m K)", ""),
    ("ana_col_cell_conductivity_y", "Conductivity Y, W/(m K)", ""),
    ("ana_col_cell_conductivity_z", "Conductivity Z, W/(m K)", ""),
    ("f_ana_cell_stops", "Frequencies that do not pass", ""),
    ("ana_col_cell_above", "Curves below", ""),
    ("ana_col_cell_from", "From", ""),
    ("ana_col_cell_to", "To", ""),
    ("ana_col_cell_wide", "Width of its middle, %", ""),
    ("f_ana_cell_waves", "Waves through the cell", ""),
    ("ana_axis_cell_phase", "Way through the directions", ""),
    ("ana_axis_cell_wave", "Frequency", ""),
    ("ana_cell_doubt", "Largest difference between boxes, %", ""),
    ("ana_cell_stop_from", "Widest stop, from", ""),
    ("ana_cell_stop_to", "Widest stop, to", ""),
    ("f_ana_cell_share", "Filled share, %", ""),
    ("f_ana_cell_range", "Also for a range of shares", ""),
    ("f_ana_cell_least", "First share, %", ""),
    ("f_ana_cell_most", "Last share, %", ""),
    ("f_ana_cell_steps", "Shares in the range", ""),
    ("f_ana_cell_foil", "Foil thickness", ""),
    ("f_ana_cell_width", "Cell, from wall to wall", ""),
    ("f_ana_cell_doubled", "Glued walls are two foils", ""),
    (
        "f_ana_cell_side_x",
        "Repeats along X after (0: its size)",
        "",
    ),
    (
        "f_ana_cell_side_y",
        "Repeats along Y after (0: its size)",
        "",
    ),
    (
        "f_ana_cell_side_z",
        "Repeats along Z after (0: its size)",
        "",
    ),
    (
        "f_ana_cell_filler",
        "Stiffness of what fills the gaps (0: empty)",
        "",
    ),
    ("f_ana_cell_filler_density", "Its density", ""),
    ("f_ana_cell_voxels", "Voxels along the cell", ""),
    (
        "f_ana_cell_constants",
        "Constants over the filled share",
        "",
    ),
    (
        "f_ana_cell_young",
        "Young's modulus over the filled share",
        "",
    ),
    (
        "f_ana_cell_shear",
        "Shear modulus over the filled share",
        "",
    ),
    ("ana_axis_cell_young", "Young's modulus", ""),
    ("ana_axis_cell_shear", "Shear modulus", ""),
    ("ana_col_cell_share", "Filled, %", ""),
    ("ana_cell_density", "Density", ""),
    ("ana_col_cell_young_x", "Ex", ""),
    ("ana_col_cell_young_y", "Ey", ""),
    ("ana_col_cell_young_z", "Ez", ""),
    ("ana_col_cell_poisson_yz", "Poisson yz", ""),
    ("ana_col_cell_poisson_xz", "Poisson xz", ""),
    ("ana_col_cell_poisson_xy", "Poisson xy", ""),
    ("ana_col_cell_shear_yz", "Gyz", ""),
    ("ana_col_cell_shear_xz", "Gxz", ""),
    ("ana_col_cell_shear_xy", "Gxy", ""),
    ("ana_col_cell_change", "Change by fineness, %", ""),
    (
        "ana_cell_change",
        "Largest change from coarser voxels to these, %",
        "",
    ),
    (
        "ana_cell_size",
        "Wall, or radius of a bar, over the cell",
        "",
    ),
    (
        "ana_cell_of_most",
        "Under even pressure, of the stiffest there can be, %",
        "",
    ),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/cell.rs",
    "crates/kangal-cmd-analysis/src/forms/cell/mod.rs",
    "crates/kangal-generate/src/even_cell.rs",
    "crates/kangal-generate/src/conducting.rs",
    "crates/kangal-generate/src/bands.rs",
    "crates/kangal-mixture/src/strewn.rs",
    "crates/kangal-handcalc/src/honeycomb.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_cell",
    summary: en("Adds a case that finds the stiffness, expansion and conductivity of a lattice, a honeycomb, a layered block or a filled resin as if it were one even material, and on request the frequencies it does not let pass."),
    when: en("Before a part is filled with a pattern: to choose the pattern and its share, or to compute a large part without drawing every wall of its filling."),
    steps: &[
        en("Analyse a part whose material is that of the walls. Its shape counts only for Body of the part."),
        en("Click Cell Constants, choose the cell, type the filled share and click OK."),
        en("Click Compute, then read the constants and the curves in Results."),
        en("Material from Cell puts them into the library as a material of its own."),
    ],
    inputs: &[
        en("Cell: six sheets, five kinds of bars, a honeycomb by formula, or the body of the part, which then repeats along X, Y and Z. Balls or rods laid by chance are made of the material of the part and lie in what fills the gaps; none touches another."),
        en("Filled share: how much of the cell is solid. With a range the table and the curves show several shares."),
        en("Repeats along: larger than the body it leaves a gap beside it, half on each side. The body must touch its neighbours somewhere, or something must fill the gaps."),
        en("What fills the gaps: a resin or a foam, by its stiffness, density, Poisson's ratio, expansion and conductivity. This is how a block of two kinds of layers is told."),
        en("Rods: their length over the diameter, and how many of them lie along X and along Y. The number of the throw brings the same places back; four boxes are computed, and their difference is shown."),
        en("Waves that do not pass: computes the waves that run through an endless block of the cells, along the edges of all directions, and lists the frequencies between their curves. The side of a cell counts here. It takes minutes."),
        en("Honeycomb: the foil, and the cell from wall to opposite wall. Y runs along the ribbon and Z along the cells."),
        en("Voxels along the cell: each case is computed twice, on these and on two thirds of them, and the difference is shown."),
    ],
    creates: en("Cell Constants.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The size of a cell makes no difference, only its proportions do. Laid by chance, about 30 % of balls find room, of long rods far less. The constants hold inside a block of many cells; a part with fewer than about five across is softer. Strength is not told."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, CELL); forms::cell -> kangal_generate::{EvenCell, waves}, kangal_mixture::Strewn, kangal_handcalc::Honeycomb", FILES, "Analysis::studies (analysis::Study)"),
}];
