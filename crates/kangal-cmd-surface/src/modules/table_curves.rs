// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `table_curves`: Curve from a Table, of a part (beside Spline in
//! WIREFRAME) and of a sketch (in CREATE) (docs/design/table-curve.md).

use crate::commands::table_curve::TableCurveCommand;
use crate::registry::{Cmd, FeatureHooks, Registrar};
use crate::workbench::WorkbenchId::{PartDesign as PD, Sketcher as SK};

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("gsd_table_curve")
            .on(PD)
            .create(|_| Box::new(TableCurveCommand::new(false)))
            .order(1246),
    );
    r.command(
        Cmd::new("sketch_table_curve")
            .on(SK)
            .create(|_| Box::new(TableCurveCommand::new(true)))
            .order(1061),
    );
    r.item("tb_wireframe", 23, "gsd_table_curve");
    r.item("tb_profile", 165, "sketch_table_curve");
    r.feature(FeatureHooks {
        kind: "TableCurve",
        command: Some("gsd_table_curve"),
        tree_icon: "gsd_table_curve",
    });
    r.help(crate::help::table_curves::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    ("gsd_table_curve", "Curve from Table", ""),
    ("gsd_table_curve_title", "Curve from a Table", ""),
    ("sketch_table_curve", "Curve from Table", ""),
    ("sketch_table_curve_title", "Curve from a Table", ""),
    (
        "prompt_tc_table",
        "Open a file of points, or paste or type a table",
        "",
    ),
    (
        "prompt_tc_plane",
        "Select a plane or a flat face for the curve, or press OK",
        "",
    ),
    (
        "prompt_tc_start",
        "Select a line, an edge or a plane for the direction at the first point, or press OK",
        "",
    ),
    (
        "prompt_tc_end",
        "Select a line, an edge or a plane for the direction at the last point, or press OK",
        "",
    ),
    (
        "prompt_tc_sketch",
        "Set how the table is read and where the curve goes, and press OK",
        "",
    ),
    ("f_tc_open", "Open File...", ""),
    ("f_tc_text", "Table (a point in each line)", ""),
    ("f_tc_file", "Follows the file", ""),
    ("f_tc_unlink", "Follow it no more", ""),
    ("f_tc_x", "Column of X (0: none)", ""),
    ("f_tc_y", "Column of Y (0: none)", ""),
    ("f_tc_z", "Column of Z (0: none)", ""),
    ("f_tc_unit", "Unit of the table", ""),
    ("opt_tc_um", "Micrometre", ""),
    ("opt_tc_mm", "Millimetre", ""),
    ("opt_tc_cm", "Centimetre", ""),
    ("opt_tc_m", "Metre", ""),
    ("opt_tc_in", "Inch", ""),
    ("opt_tc_ft", "Foot", ""),
    ("f_tc_heads", "Find the headings by itself", ""),
    ("f_tc_skip", "Lines to leave out at the top", ""),
    ("f_tc_way", "Curve", ""),
    ("opt_tc_through", "Spline through every point", ""),
    ("opt_tc_smoothed", "Smoothed within a tolerance", ""),
    ("opt_tc_lines", "Lines from point to point", ""),
    ("f_tc_tolerance", "Tolerance", ""),
    ("f_tc_closed", "Closed", ""),
    ("f_tc_corners", "Corners at points (3, 17)", ""),
    ("f_tc_by_angle", "Corners where the points turn sharply", ""),
    ("f_tc_corner_angle", "Turn of a corner", ""),
    ("f_tc_start", "Direction at the start", ""),
    ("f_tc_end", "Direction at the end", ""),
    ("f_tc_plane", "Plane (none: the part's axes)", ""),
    ("f_tc_at_x", "X of the table's origin", ""),
    ("f_tc_at_y", "Y of the table's origin", ""),
    ("f_tc_at_z", "Z of the table's origin", ""),
    ("f_tc_scale", "Scale", ""),
    ("f_tc_angle", "Turned by", ""),
    ("f_tc_mirror", "Turned over (Y counts the other way)", ""),
    ("f_tc_info", "Read", ""),
    ("f_tc_note", "Note", ""),
    ("f_tc_sheet", "A surface over rows of points", ""),
    ("f_tc_per_row", "Points in a row (0: an empty line parts the rows)", ""),
    ("f_tc_sheet_closed", "Closed from the last row to the first", ""),
    ("f_tc_degree_across", "Degree across the rows", ""),
    ("f_tc_degree_along", "Degree along the rows", ""),
    ("tc_rows", "{} rows", ""),
    (
        "err_tc_rows",
        "A surface needs two rows or more: part them by an empty line, or give the Points in a row",
        "A surface needs two rows or more: part them by an empty line, or give the Points in a row",
    ),
    (
        "err_tc_row_length",
        "The number of points is no whole number of rows (points / in a row)",
        "The number of points is no whole number of rows (points / in a row)",
    ),
    (
        "err_tc_short_row",
        "A row has too few points (row)",
        "A row has too few points (row)",
    ),
    (
        "err_tc_twice",
        "A row has the same point twice in a row (row)",
        "A row has the same point twice in a row (row)",
    ),
    (
        "err_tc_uneven",
        "Rows of different length take neither a tolerance nor closing from the last to the first; a tolerance must be above zero",
        "Rows of different length take neither a tolerance nor closing from the last to the first; a tolerance must be above zero",
    ),
    ("tc_points", "{} points", ""),
    ("tc_heads", "{} line(s) of headings left out", ""),
    ("tc_edges", "{} edges", ""),
    ("tc_off", "the farthest point lies {} off", ""),
    ("err_tc_empty", "The table has no line with numbers", ""),
    ("err_tc_no_column", "Give at least one column", ""),
    ("err_tc_cell", "A cell of the table is no number (line: text)", ""),
    (
        "err_tc_short",
        "A line of the table lacks a column (line, column)",
        "",
    ),
    ("err_tc_many", "The table has more points than a curve may have", ""),
    ("err_tc_few", "Too few points for the curve (needed)", ""),
    ("err_tc_large", "The points are too far away", ""),
    ("err_tc_scale", "The scale must be above zero", ""),
    ("err_tc_tolerance", "The tolerance must be above zero", ""),
    ("err_tc_corner", "The table has no point of this number", ""),
    (
        "err_tc_corner_text",
        "Give the numbers of points from 1, separated by commas",
        "",
    ),
    (
        "err_tc_failed",
        "No curve can be made between these points",
        "",
    ),
    (
        "err_tc_support",
        "This sketch lies on no plane or flat face a curve can follow; make the curve outside the sketch and project it",
        "",
    ),
    ("err_tc_not_text", "The file is no text", ""),
    (
        "note_tc_changed",
        "The file of a curve has other points now; Update takes them",
        "",
    ),
    (
        "note_tc_unreadable",
        "The file of a curve cannot be read; the curve keeps its points",
        "",
    ),
];
