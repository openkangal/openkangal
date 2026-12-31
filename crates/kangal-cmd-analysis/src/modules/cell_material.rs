// SPDX-License-Identifier: AGPL-3.0-or-later
//! Material from Cell (docs/design/even-cell.md).

use crate::commands::cell_material::CellMaterial;
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

const ID: &str = "ana_cell_material";

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new(ID)
            .on(ANA)
            .create(|_| Box::new(CellMaterial::default())),
    );
    r.item("tb_ana_solution", 72, ID);
    r.strings(TEXT);
    r.help(HELP);
    r.icons(&[(ID, ICON)]);
}

/// A cell that goes into a full block.
const ICON: &[Stroke] = &[
    Stroke::Closed(
        Accent,
        &[(0.08, 0.1), (0.42, 0.1), (0.42, 0.44), (0.08, 0.44)],
    ),
    Stroke::Line(Accent, &[(0.08, 0.1), (0.42, 0.44)]),
    Stroke::Line(Accent, &[(0.42, 0.1), (0.08, 0.44)]),
    Stroke::Arrow(Plain, (0.46, 0.46), (0.6, 0.6)),
    Stroke::Closed(
        Plain,
        &[(0.54, 0.62), (0.94, 0.62), (0.94, 0.94), (0.54, 0.94)],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    (ID, "Material from Cell", ""),
    (
        "prompt_ana_cell_material",
        "OK puts the constants of the cell into your library as a material",
        "",
    ),
    ("f_ana_cell_row", "Filled share", ""),
    ("f_ana_cell_name", "Name", ""),
    (
        "err_ana_cell_none",
        "Compute a Cell Constants or a Fibres in Resin case first",
        "",
    ),
    ("err_ana_cell_name", "Give the material a name", ""),
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: ID,
    summary: en("Puts the constants of a lattice, a honeycomb, a layered cell or fibres in resin into your library as a material with directions."),
    when: en("When a part is to be computed as if its filling were one even material."),
    steps: &[
        en("Compute a Cell Constants or a Fibres in Resin case, then click Material from Cell."),
        en("Choose the filled share when there are several, type a name and click OK."),
        en("Give the material to a body in the Material window."),
    ],
    inputs: &[
        en("Case: asked for only when several have constants."),
        en("Filled share: a line of the table of the case. The one asked for first is chosen."),
        en("Name: one your library has is replaced."),
    ],
    creates: en("A material in your own library. The document does not change, so there is no undo step; delete it in the Material window."),
    shortcuts: NONE,
    tips: en("Expansion and conductivity come along as far as the case knows them, and of an empty cell the heat capacity of its walls. Strength and damping are not known. A ply made so can be laid in a layup. A study that takes one stiffness for all directions uses that along X."),
    dev: dev("commands::cell_material::CellMaterial -> Library::put_on", &["crates/kangal-cmd-analysis/src/commands/cell_material.rs", "crates/kangal-model/src/material/library.rs"], "Library::own (kangal_matdata::Material)"),
}];
