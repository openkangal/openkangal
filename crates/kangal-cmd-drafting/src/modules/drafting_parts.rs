// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `drafting` about views of products and parts
//! (docs/design/drawing-parts.md): the line of an edge, views on another
//! sheet, the table of bends, and the rows of views that belong to them.

use crate::commands::bend_table::BendTable;
use crate::commands::edge_line::EdgeLine;
use crate::commands::view_to_sheet::ViewToSheet;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Drafting as DRW;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("drw_edge_line")
            .on(DRW)
            .create(|_| Box::<EdgeLine>::default()),
    );
    r.command(
        Cmd::new("drw_view_to_sheet")
            .on(DRW)
            .create(|_| Box::<ViewToSheet>::default()),
    );
    r.command(
        Cmd::new("drw_bend_table")
            .on(DRW)
            .create(|_| Box::<BendTable>::default()),
    );
    r.item("tb_drw_views", 67, "drw_edge_line");
    r.item("tb_drw_views", 72, "drw_view_to_sheet");
    r.item("tb_drw_tables", 57, "drw_bend_table");
    r.help(crate::help::drafting_parts::ENTRIES);
    r.strings(TEXT);
}

const TEXT: &[(&str, &str, &str)] = &[
    ("drw_edge_line", "Line of an Edge", ""),
    (
        "prompt_drw_edge_line",
        "Click the edges that are to be drawn otherwise, then OK",
        "",
    ),
    ("f_drw_edge_count", "Edges", ""),
    ("f_drw_edge_pen", "Drawn", ""),
    ("f_drw_edges_back", "All edges of the view as before first", ""),
    ("drw_edge_off", "Not at all", ""),
    ("drw_edge_thin", "Thin", ""),
    ("drw_edge_dashed", "Dashed", ""),
    ("drw_edge_phantom", "Two dots", ""),
    ("drw_edge_own", "By itself", ""),
    ("err_drw_edge_none", "Click an edge of a view first", ""),
    (
        "err_drw_edge_view",
        "Select the view whose edges are to be as before, then start again",
        "",
    ),
    ("drw_view_to_sheet", "View to Sheet", ""),
    (
        "prompt_drw_to_sheet",
        "Choose the sheet the view goes to",
        "",
    ),
    ("f_drw_to_sheet", "Sheet", ""),
    ("drw_to_new_sheet", "A new sheet", ""),
    ("f_drw_to_copy", "A copy; this one stays", ""),
    ("f_drw_to_family", "With the views made from it", ""),
    ("drw_bend_table", "Table of Bends", ""),
    ("prompt_drw_bend_table", "Click an unfolded view", ""),
    (
        "err_drw_no_bends",
        "This view shows no bends: use the Unfolded View of a sheet metal part",
        "",
    ),
    ("f_drw_scene", "Components as in", ""),
    ("drw_scene_now", "The product as it stands", ""),
    ("f_drw_second", "Besides, thin, as in", ""),
    ("drw_scene_none", "No second place", ""),
    ("f_drw_parts", "Parts (click to change)", ""),
    ("drw_part_whole", "Drawn", ""),
    ("drw_part_off", "Left out", ""),
    ("drw_part_thin", "Thin", ""),
    ("drw_part_phantom", "As a neighbour", ""),
    ("f_drw_cut_away", "Cut away", ""),
    ("drw_away_none", "Nothing", ""),
    ("drw_away_quarter", "A quarter", ""),
    ("drw_away_half_x", "The half along X", ""),
    ("drw_away_half_y", "The half along Y", ""),
    ("f_drw_away_x", "Down to X", ""),
    ("f_drw_away_y", "Down to Y", ""),
    ("f_drw_away_z", "Down to Z", ""),
    ("f_drw_hatch_black", "Fill what is thinner than 1 mm", ""),
    ("f_drw_ribs_whole", "Ribs cut along not hatched", ""),
    ("f_drw_corner", "From", ""),
    ("drw_corner_right_above", "Right, above, front", ""),
    ("drw_corner_left_above", "Left, above, front", ""),
    ("drw_corner_right_above_behind", "Right, above, behind", ""),
    ("drw_corner_left_above_behind", "Left, above, behind", ""),
    ("drw_corner_right_below", "Right, below, front", ""),
    ("drw_corner_left_below", "Left, below, front", ""),
    ("drw_corner_right_below_behind", "Right, below, behind", ""),
    ("drw_corner_left_below_behind", "Left, below, behind", ""),
    ("f_drw_axes_kind", "Axes", ""),
    ("drw_axes_equal", "All alike", ""),
    ("drw_axes_half_depth", "Depth at half", ""),
    ("f_drw_letter", "Letter", ""),
    ("f_drw_cut_points", "Cut line (x, y; x, y)", ""),
    (
        "err_drw_cut_points",
        "Give the points of the cut line in mm of the view it is in: -50, 0; 50, 0. Further cuts go on from the one before",
        "",
    ),
    (
        "err_drw_letter",
        "Every section, detail and auxiliary view needs a letter of its own, three signs at most",
        "",
    ),
];
