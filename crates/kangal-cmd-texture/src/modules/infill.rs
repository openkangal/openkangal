// SPDX-License-Identifier: AGPL-3.0-or-later
//! Infill of the module `generative_texture` (docs/design/infill.md): the
//! command and its texts.

use crate::commands::{GenTextureCommand, GtTool};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.help(crate::help::infill::ENTRIES);
    r.strings(TEXT);
    r.command(
        Cmd::new("gt_infill")
            .on(PD)
            .create(|_| Box::new(GenTextureCommand::new(GtTool::Infill)))
            .order(1301),
    );
    r.item("tb_gt_fields", 25, "gt_infill");
}

/// `(key, English, Turkish)`: the UI is English only for now.
const TEXT: &[(&str, &str, &str)] = &[
    ("gt_infill", "Infill", ""),
    ("gt_infill_title", "Infill Definition", ""),
    (
        "prompt_gt_build",
        "Select a plane, a line or an axis for the build direction (none: Z)",
        "",
    ),
    ("f_gt_size_by", "Set by", ""),
    ("gt_size_density", "Density", ""),
    ("gt_size_cell", "Cell size", ""),
    ("f_gt_density", "Density, %", ""),
    ("f_gt_cell_used", "Cell size", ""),
    ("f_gt_turn", "Turn", ""),
    ("f_gt_skin_side", "Skin at the sides", ""),
    ("f_gt_skin_top", "Skin at the top", ""),
    ("f_gt_skin_bottom", "Skin at the bottom", ""),
    ("gt_grade_near", "Near the skin", ""),
    ("f_gt_wall_near", "Wall at the surface", ""),
    ("f_gt_near", "Down to a depth of", ""),
    ("f_gt_share_inside", "Solid under the skin, %", ""),
    ("f_gt_share_part", "Solid of the whole body, %", ""),
    ("gt_infill_lines", "Lines", ""),
    ("gt_infill_grid", "Grid", ""),
    ("gt_infill_triangles", "Triangles", ""),
    (
        "gt_infill_triangles_hexagons",
        "Triangles with hexagons",
        "",
    ),
    ("gt_infill_honeycomb", "Honeycomb", ""),
    ("gt_infill_wavy", "Wavy", ""),
    ("gt_infill_cross", "Cross", ""),
    ("gt_infill_corner_cubes", "Cubes on their corner", ""),
    ("gt_infill_quarter_cubes", "Quarter cubes", ""),
    ("gt_infill_space_honeycomb", "Honeycomb in space", ""),
    ("gt_infill_rings", "Rings along the outline", ""),
    ("gt_infill_spiral", "Spiral along the outline", ""),
    ("gt_infill_tree", "Tree under the top", ""),
    (
        "err_gt_infill_values",
        "The density must lie between 0 and 95 %, the wall must be over 0 and thinner than the cell, and no skin below 0",
        "",
    ),
    ("err_gt_infill", "The infill cannot be made", ""),
];
