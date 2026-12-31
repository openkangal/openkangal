// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lattice from Result (docs/design/geometry-from-results.md).

use crate::commands::results::Sizes;
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

const ID: &str = "ana_lattice_from_result";

pub(super) fn register(r: &mut Registrar) {
    r.command(Cmd::new(ID).on(ANA).create(|_| Box::new(Sizes::default())));
    r.item("tb_ana_solution", 71, ID);
    r.strings(TEXT);
    r.help(HELP);
    r.icons(&[(ID, ICON)]);
}

/// Bars that grow thicker from one side to the other.
const ICON: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.08, 0.12), (0.92, 0.12), (0.92, 0.88), (0.08, 0.88)],
    ),
    Stroke::Line(Plain, &[(0.24, 0.12), (0.24, 0.88)]),
    Stroke::Line(Accent, &[(0.42, 0.12), (0.42, 0.88)]),
    Stroke::Line(Accent, &[(0.46, 0.12), (0.46, 0.88)]),
    Stroke::Line(Accent, &[(0.66, 0.12), (0.66, 0.88)]),
    Stroke::Line(Accent, &[(0.71, 0.12), (0.71, 0.88)]),
    Stroke::Line(Accent, &[(0.76, 0.12), (0.76, 0.88)]),
    Stroke::Line(Plain, &[(0.08, 0.5), (0.92, 0.5)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    (ID, "Lattice from Result", ""),
    (
        "prompt_ana_lattice_from_result",
        "Choose the value and the pattern, then OK puts it into the part as a new feature",
        "",
    ),
    ("f_ana_sizes_body", "Body", ""),
    ("f_ana_sizes_pattern", "Pattern", ""),
    ("f_ana_sizes_cell", "Cell size", ""),
    (
        "f_ana_sizes_low",
        "Wall or strut radius where the value is low",
        "",
    ),
    (
        "f_ana_sizes_high",
        "Wall or strut radius where the value is high",
        "",
    ),
    ("f_ana_sizes_skin", "Solid skin", ""),
    ("f_ana_sizes_smooth", "Evened over", ""),
    ("f_ana_sizes_range", "Set what is low and high", ""),
    ("f_ana_sizes_from", "Low", ""),
    ("f_ana_sizes_to", "High", ""),
    ("f_ana_sizes_filled", "Filled, without the skin", ""),
    ("f_ana_sizes_ask", "How stiff is the filling?", ""),
    ("f_ana_sizes_stiff", "Stiffness, thin to thick", ""),
    (
        "err_ana_sizes_material",
        "The body has no material with a stiffness",
        "",
    ),
    ("ana_fill_gyroid", "Gyroid", ""),
    ("ana_fill_schwarz_p", "Schwarz P", ""),
    ("ana_fill_diamond", "Diamond", ""),
    ("ana_fill_iwp", "I-WP", ""),
    ("ana_fill_neovius", "Neovius", ""),
    ("ana_fill_frd", "F-RD", ""),
    ("ana_fill_cubic", "Bars, cubic", ""),
    ("ana_fill_bcc", "Bars, body-centred", ""),
    ("ana_fill_fcc", "Bars, face-centred", ""),
    ("ana_fill_octet", "Bars, octet", ""),
    ("ana_fill_kelvin", "Bars, Kelvin cell", ""),
    ("ana_fill_lines", "Walls, lines", ""),
    ("ana_fill_grid", "Walls, grid", ""),
    ("ana_fill_triangles", "Walls, triangles", ""),
    (
        "ana_fill_triangles_hexagons",
        "Walls, triangles with hexagons",
        "",
    ),
    ("ana_fill_honeycomb", "Walls, honeycomb", ""),
    ("ana_fill_wavy", "Walls, wavy", ""),
    ("ana_fill_cross", "Walls, cross", ""),
    ("ana_fill_corner_cubes", "Walls, cubes on their corner", ""),
    ("ana_fill_quarter_cubes", "Walls, quarter cubes", ""),
    ("ana_fill_space_honeycomb", "Walls, honeycomb in space", ""),
    (
        "err_ana_sizes_mesh",
        "The inside of the part is not at hand: compute the case again",
        "",
    ),
    (
        "err_ana_sizes_none",
        "This value gives no sizes in the body: choose another one",
        "",
    ),
    (
        "err_ana_sizes_wall",
        "The walls or struts are too thick for the cell: larger cells or thinner walls",
        "",
    ),
];

const FILES: &[&str] = &[
    "crates/kangal-cmd-analysis/src/commands/results/sizes.rs",
    "crates/kangal-cmd-analysis/src/commands/results/sizes_read.rs",
    "crates/kangal-generate/src/sizing.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: ID,
    summary: en("Fills the analysed body with a pattern whose walls or struts are thick where a result is high and thin where it is low."),
    when: en("When a part that is printed should be light but strong where it is loaded, or should carry heat away where it is hot."),
    steps: &[
        en("Compute the case, then click Lattice from Result."),
        en("Choose the value to follow, the pattern and the two sizes, and look at the share that will be filled."),
        en("Click OK. The part has a new feature."),
    ],
    inputs: &[
        en("Value: any that the pictures of the case show, for a case with several steps in the step chosen."),
        en("Pattern and cell size: sheets that run through each other, or bars. The cells are as large everywhere."),
        en("Wall or strut radius where the value is low, and where it is high. The first may be the larger one, for a safety factor say."),
        en("Solid skin: this thickness under the faces of the body stays solid; 0 leaves it out."),
        en("Evened over: the sizes are averaged over this radius, so that no wall jumps."),
        en("How stiff is the filling?: Young's modulus of large blocks of these cells, along their edges, where they are thinnest and where they are thickest."),
        en("Set what is low and high: without it these are the values that 5 and 95 per cent of the body stay below, so a single peak counts little."),
    ],
    creates: en("TPMS Fill.n or Lattice Fill.n in the part, whose sizes are kept in it: one undo step, undone together with one of the analysis. Its dialog changes the pattern, the cells and the least and the largest size."),
    shortcuts: NONE,
    tips: en("The filled share is measured on a cell of the pattern; the skin comes on top. How stiff is the filling? tells the stiffness of cells with the least and the largest size; Cell Constants tells more. The strength is not foreseen: mesh the filled body and compute it in a static case. The body itself stays in the part. The sizes stay as they were made when the design changes: compute and make them again."),
    dev: dev("commands::results::Sizes -> Workspace::add_given_features", FILES, "FeatureKind::Implicit(ImplicitBody { grading: Stored, grids, origin })"),
}];
