// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `drafting` for unfolded, broken, limited and opened views, slope,
//! taper and curve dimensions, title blocks and tables from files
//! (docs/design/drawing-views.md): commands and texts. Their places on the
//! ribbon are in `drafting.rs`.

use crate::commands::drawing_dims::{DimMode, DimensionTool};
use crate::commands::drawing_views::{ViewCommand, Which};
use crate::commands::sheet_template::TemplateCommand;
use crate::commands::table_file::TableFile;
use crate::commands::view_breaks::BreakView;
use crate::commands::view_limit::RegionCommand;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Drafting as DRW;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("drw_unfolded_view")
            .on(DRW)
            .create(|_| Box::new(ViewCommand::new(Which::Unfolded))),
    );
    r.command(
        Cmd::new("drw_break_view")
            .on(DRW)
            .create(|_| Box::new(BreakView::new())),
    );
    r.command(
        Cmd::new("drw_limit_view")
            .on(DRW)
            .create(|_| Box::new(RegionCommand::limit())),
    );
    r.command(
        Cmd::new("drw_breakout_view")
            .on(DRW)
            .create(|_| Box::new(RegionCommand::breakout())),
    );
    r.command(
        Cmd::new("drw_dim_slope")
            .on(DRW)
            .create(|_| Box::new(DimensionTool::new(DimMode::Slope))),
    );
    r.command(
        Cmd::new("drw_dim_taper")
            .on(DRW)
            .create(|_| Box::new(DimensionTool::new(DimMode::Taper))),
    );
    r.command(
        Cmd::new("drw_dim_curve")
            .on(DRW)
            .create(|_| Box::new(DimensionTool::new(DimMode::Curve))),
    );
    r.command(
        Cmd::new("drw_sheet_template")
            .on(DRW)
            .create(|_| Box::new(TemplateCommand::default())),
    );
    r.command(
        Cmd::new("drw_table_file")
            .on(DRW)
            .create(|_| Box::new(TableFile::new())),
    );
    r.help(crate::help::drafting_views::ENTRIES);
    r.strings(TEXT);
}

const TEXT: &[(&str, &str, &str)] = &[
    // Broken View.
    ("drw_break_view", "Broken View", ""),
    (
        "prompt_drw_break_from",
        "Click where the break begins, or type it",
        "",
    ),
    ("prompt_drw_break_to", "Click where the break ends", ""),
    ("f_drw_break_axis", "Take out", ""),
    ("drw_break_across", "Of the width", ""),
    ("drw_break_down", "Of the height", ""),
    ("f_drw_break_from", "From", ""),
    ("f_drw_break_to", "To", ""),
    ("f_drw_breaks", "Breaks", ""),
    ("f_drw_break_gap", "Gap on paper", ""),
    ("f_drw_break_line", "Break line", ""),
    ("drw_break_zigzag", "Zigzag", ""),
    ("drw_break_wavy", "Wavy", ""),
    ("drw_break_straight", "Straight", ""),
    ("drw_break_none", "None", ""),
    ("f_drw_break_turn", "Turned by", ""),
    ("f_drw_break_along", "Along an Edge...", ""),
    (
        "prompt_drw_break_along",
        "Click a straight edge that runs along the part",
        "",
    ),
    ("f_drw_break_in_line", "Views in line too", ""),
    (
        "err_drw_break_beside",
        "The break lies beside the part: click inside the view",
        "",
    ),
    (
        "err_drw_break_end",
        "The break takes an end of the part away: leave a piece on both sides, or use Limit View",
        "",
    ),
    // Limit View.
    ("drw_limit_view", "Limit View", ""),
    ("f_drw_limit", "Show", ""),
    ("drw_limit_none", "Whole view", ""),
    ("drw_limit_half", "Half", ""),
    ("drw_limit_circle", "Circle", ""),
    ("drw_limit_outline", "Drawn outline", ""),
    ("prompt_drw_limit_none", "OK shows the whole view again", ""),
    (
        "prompt_drw_region_half",
        "Click where the view is halved: a hole or round body gives its axis; OK",
        "",
    ),
    (
        "prompt_drw_region_circle",
        "Click the centre of the circle, then a point of it",
        "",
    ),
    (
        "prompt_drw_region_outline",
        "Click the points of the outline; click the first again to close it, or OK",
        "",
    ),
    ("f_drw_half_side", "Half", ""),
    ("drw_side_left", "Left", ""),
    ("drw_side_right", "Right", ""),
    ("drw_side_top", "Upper", ""),
    ("drw_side_bottom", "Lower", ""),
    ("f_drw_half_at", "Halved at", ""),
    ("f_drw_outline_points", "Points", ""),
    ("f_drw_outline_rounded", "Smooth", ""),
    ("f_drw_limit_edge", "Draw the edge", ""),
    (
        "err_drw_outline_few",
        "The outline needs three points or more that do not lie on one line",
        "",
    ),
    (
        "err_drw_region_beside",
        "Nothing of the part is inside: click in the view",
        "",
    ),
    // Broken-out Section.
    ("drw_breakout_view", "Broken-out Section", ""),
    ("f_drw_open_area", "Region", ""),
    ("f_drw_cut_at", "Cut", ""),
    ("drw_cut_axis", "Through the axis", ""),
    ("drw_cut_depth", "At a depth", ""),
    ("f_drw_open_depth", "Depth from the front", ""),
    ("f_drw_openings", "Cut open", ""),
    (
        "err_drw_no_axis",
        "No hole or round body lies under the outline: choose Cut, At a depth",
        "",
    ),
    (
        "err_drw_cut",
        "The part could not be cut here: move the cut a little",
        "",
    ),
    (
        "err_drw_not_projected",
        "The view of this part could not be made",
        "",
    ),
    (
        "err_drw_source_closed",
        "The part of this view is not open: open it, then try again",
        "",
    ),
    // Section, detail, auxiliary and front views.
    ("f_drw_aligned", "Cut with bends", ""),
    (
        "prompt_drw_cut_aligned",
        "Click the ends of the first leg, then the end of each further leg; OK",
        "",
    ),
    (
        "prompt_drw_aux_edge",
        "Click the line to look square at, or type the angle",
        "",
    ),
    (
        "prompt_drw_aux_side",
        "Click on the side of the part the view goes to",
        "",
    ),
    ("f_drw_fit", "Fit the sheet", ""),
    ("f_drw_with", "Other views", ""),
    ("drw_with_none", "None", ""),
    ("drw_with_usual", "From the left and above", ""),
    (
        "drw_with_usual_iso",
        "From the left and above, isometric",
        "",
    ),
    ("drw_with_all", "All five", ""),
    ("drw_with_all_iso", "All five, isometric", ""),
    ("f_drw_named", "Look as a named view", ""),
    // Views that do not go on the sheet.
    (
        "err_drw_no_room",
        "The views do not go on the sheet at this scale. Choose below what to change",
        "",
    ),
    (
        "prompt_drw_no_room",
        "No room on the sheet: take the scale or the sheet that fits, or change the values",
        "",
    ),
    ("f_drw_room", "No room on the sheet", ""),
    ("f_drw_room_needs", "Needed", ""),
    ("f_drw_room_has", "Inside the frame", ""),
    ("f_drw_room_fit_scale", "Scale that fits", ""),
    ("f_drw_room_fit_sheet", "Sheet that fits", ""),
    ("f_drw_room_scale", "Use this scale", ""),
    ("f_drw_room_sheet", "Use this sheet", ""),
    ("f_drw_room_over", "Place them all the same", ""),
    (
        "note_drw_views_moved",
        "The views lined up with it were moved to make room: {}",
        "",
    ),
    (
        "note_drw_room_paper",
        "The sheet has another size now: {}",
        "",
    ),
    // Unfolded View.
    ("drw_unfolded_view", "Unfolded View", ""),
    (
        "prompt_drw_unfolded",
        "Choose the sheet metal part; OK lays it flat on the sheet",
        "",
    ),
    ("f_drw_other_side", "From the other side", ""),
    (
        "err_drw_no_flat",
        "This part has no sheet metal that can be laid flat",
        "",
    ),
    // Dimensions.
    ("drw_dim_slope", "Slope Dimension", ""),
    ("drw_dim_taper", "Taper Dimension", ""),
    ("drw_dim_curve", "Curve Length", ""),
    (
        "prompt_drw_dim_slope",
        "Click the sloping line, then the line it is measured against if it is not horizontal",
        "",
    ),
    ("prompt_drw_dim_taper", "Click a side of the cone", ""),
    (
        "prompt_drw_dim_curve",
        "Click an arc, a circle or a curve",
        "",
    ),
    ("f_drw_dim_below", "Text below", ""),
    ("f_drw_dim_slope", "Written as", ""),
    ("drw_slope_ratio", "Ratio 1:10", ""),
    ("drw_slope_percent", "Percent", ""),
    ("drw_slope_angle", "Angle", ""),
    ("f_drw_dim_half", "Half dimension", ""),
    // Files.
    ("drw_sheet_template", "Title Block from File", ""),
    (
        "prompt_drw_template_file",
        "Choose the DXF file with the title block or the frame",
        "",
    ),
    ("prompt_drw_template_ok", "OK puts it on the sheets", ""),
    ("f_drw_template", "Title block", ""),
    ("drw_template_built_in", "Built-in", ""),
    ("f_drw_template_open", "Open File...", ""),
    ("f_drw_template_sheets", "Put it on", ""),
    ("drw_template_all", "Every sheet", ""),
    ("drw_template_this", "This sheet", ""),
    ("drw_template_following", "The sheets after the first", ""),
    (
        "err_drw_template_one_sheet",
        "The drawing has one sheet only: none follows it",
        "",
    ),
    ("drw_table_file", "Table from File", ""),
    (
        "prompt_drw_table_file",
        "Choose the CSV or tab separated file",
        "",
    ),
    ("f_drw_table_read", "Rows read", ""),
    ("f_drw_table_follows", "Follow the file", ""),
    (
        "note_drw_table_changed",
        "{} has changed: Update takes its rows into the drawing",
        "",
    ),
    (
        "note_drw_table_unreadable",
        "{} cannot be read; the table keeps its rows",
        "",
    ),
    ("err_drw_no_table_file", "Choose a table file first", ""),
];
