// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `drafting` about the drawing as a whole
//! (docs/design/drawing-sheets.md): its lines and letters, the notes and the
//! list of changes of the title block, copies and the order of sheets,
//! balloons in rows, rings of holes and the surface sign of a sheet.

use crate::commands::balloon_rows::ArrangeBalloons;
use crate::commands::change_list::ChangesTool;
use crate::commands::drawing_style::StyleTool;
use crate::commands::hole_ring::HoleRingTool;
use crate::commands::sheet_notes::NotesTool;
use crate::commands::sheet_order::{CopySheet, MoveSheet};
use crate::commands::surface_rows::GeneralSign;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Drafting as DRW;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("drw_style")
            .on(DRW)
            .create(|_| Box::<StyleTool>::default()),
    );
    r.command(
        Cmd::new("drw_sheet_notes")
            .on(DRW)
            .create(|_| Box::<NotesTool>::default()),
    );
    r.command(
        Cmd::new("drw_changes")
            .on(DRW)
            .create(|_| Box::<ChangesTool>::default()),
    );
    r.command(
        Cmd::new("drw_copy_sheet")
            .on(DRW)
            .create(|_| Box::new(CopySheet)),
    );
    r.command(
        Cmd::new("drw_move_sheet")
            .on(DRW)
            .create(|_| Box::<MoveSheet>::default()),
    );
    r.command(
        Cmd::new("drw_arrange_balloons")
            .on(DRW)
            .create(|_| Box::<ArrangeBalloons>::default()),
    );
    r.command(
        Cmd::new("drw_hole_ring")
            .on(DRW)
            .create(|_| Box::<HoleRingTool>::default()),
    );
    r.command(
        Cmd::new("drw_general_roughness")
            .on(DRW)
            .create(|_| Box::new(GeneralSign::new())),
    );
    r.item("tb_drw_sheets", 15, "drw_copy_sheet");
    r.item("tb_drw_sheets", 22, "drw_style");
    r.item("tb_drw_sheets", 24, "drw_sheet_notes");
    r.item("tb_drw_sheets", 26, "drw_changes");
    r.item("tb_drw_sheets", 55, "drw_move_sheet");
    r.item("tb_drw_tables", 35, "drw_arrange_balloons");
    r.item("tb_drw_geometry", 40, "drw_hole_ring");
    r.item("tb_drw_annotations", 115, "drw_general_roughness");
    r.help(crate::help::drafting_sheets::ENTRIES);
    r.strings(TEXT);
}

const TEXT: &[(&str, &str, &str)] = &[
    ("drw_style", "Drawing Style", ""),
    (
        "prompt_drw_style",
        "Choose how wide lines and how high letters are on all sheets",
        "",
    ),
    ("f_drw_style_by", "Lines and letters", ""),
    ("drw_style_before", "0.5 mm, letters 3.5 mm", ""),
    ("drw_style_paper", "By the paper", ""),
    ("drw_style_own", "My own", ""),
    ("f_drw_style_thick", "Visible edges", ""),
    ("f_drw_style_letters", "Letters", ""),
    ("f_drw_style_dimensions", "Letters of dimensions", ""),
    ("f_drw_style_arrow", "Arrow heads", ""),
    (
        "err_drw_style",
        "Lines go from 0.05 to 5 mm, letters and arrow heads from 1 to 50 mm",
        "",
    ),
    ("drw_sheet_notes", "Notes of the Block", ""),
    (
        "prompt_drw_sheet_notes",
        "Type what holds for the whole drawing; empty rows are not drawn",
        "",
    ),
    ("f_drw_notes_for", "For", ""),
    ("drw_notes_all_sheets", "All sheets", ""),
    ("drw_notes_this_sheet", "This sheet", ""),
    ("f_drw_note_tolerance", "General tolerance", ""),
    ("f_drw_note_edges", "Edges", ""),
    ("f_drw_note_surface", "Surface", ""),
    ("f_drw_note_units", "Units", ""),
    ("f_drw_note_copyright", "Copyright", ""),
    ("f_drw_note_own", "Others (name = text)", ""),
    (
        "err_drw_note_own",
        "Each line is a name, = and a text: Heat treatment = tempered",
        "",
    ),
    ("drw_changes", "List of Changes", ""),
    ("prompt_drw_changes", "Add a change, or OK", ""),
    (
        "prompt_drw_change_place",
        "Describe the change; a click on the sheet gives it its zone",
        "",
    ),
    ("f_drw_change_list", "Changes", ""),
    ("f_drw_change_add", "Add", ""),
    ("f_drw_change_remove", "Remove", ""),
    ("f_drw_change_vault", "Take from the vault", ""),
    ("f_drw_change_letter", "Letter", ""),
    ("f_drw_change_text", "Change", ""),
    ("f_drw_change_zone", "Zone", ""),
    ("f_drw_change_date", "Date", ""),
    ("f_drw_change_who", "Changed by", ""),
    ("f_drw_change_approved", "Approved by", ""),
    ("f_drw_change_mark", "Flag where I click", ""),
    (
        "err_drw_change_letter",
        "Every change needs a letter of its own",
        "",
    ),
    ("err_drw_change_text", "Say of every change what it is", ""),
    (
        "err_drw_change_zone",
        "This is outside the grid of the sheet: type the zone, or click inside the frame",
        "",
    ),
    ("drw_copy_sheet", "Copy Sheet", ""),
    (
        "prompt_drw_copy_sheet",
        "Copies the active sheet with all on it",
        "",
    ),
    ("drw_move_sheet", "Move Sheet", ""),
    ("f_drw_sheet_place", "Place", ""),
    (
        "err_drw_one_sheet",
        "The drawing has one sheet only: there is no order to change",
        "",
    ),
    ("drw_arrange_balloons", "Arrange Balloons", ""),
    (
        "prompt_drw_arrange_balloons",
        "Click the view whose balloons are to stand in rows",
        "",
    ),
    ("f_drw_balloon_distance", "Distance from the view", ""),
    ("f_drw_balloon_more", "Beside it (2, 3)", ""),
    (
        "err_drw_balloons_none",
        "There are no balloons here: place them, or Generate Balloons",
        "",
    ),
    (
        "err_drw_balloons_room",
        "There is no room round this view for all its balloons: move the view, or take another distance",
        "",
    ),
    ("drw_hole_ring", "Ring of Holes", ""),
    (
        "prompt_drw_ring_pick",
        "Click a hole: those evenly spread with it come along",
        "",
    ),
    (
        "prompt_drw_ring_more",
        "Click the other holes of the ring, three at least",
        "",
    ),
    (
        "prompt_drw_ring_ok",
        "OK draws the ring; a click takes a hole in or out",
        "",
    ),
    ("f_drw_ring_holes", "Holes", ""),
    (
        "err_drw_ring",
        "A ring goes through the centres of three holes or more that do not stand in a line",
        "",
    ),
    ("drw_general_roughness", "General Roughness", ""),
    (
        "prompt_drw_general_roughness",
        "Click where the sign for the whole sheet goes, or OK: above the title block",
        "",
    ),
    ("f_drw_rough_general", "Roughness (empty: the most used)", ""),
    ("f_drw_rough_b", "Second requirement", ""),
    ("f_drw_rough_d", "Lay (=, X, M)", ""),
    ("f_drw_rough_e", "Machining allowance", ""),
    ("f_drw_text_width", "Width (0: any)", ""),
    ("f_drw_gdt_marks", "After the value (P10, F, T, CZ)", ""),
    ("f_drw_gdt_marks2", "After the second value", ""),
    ("f_drw_gdt_ball", "Zone is a ball", ""),
    ("f_drw_gdt_above", "Text above", ""),
    ("f_drw_gdt_below", "Text below", ""),
    (
        "err_drw_gdt_marks",
        "After the value stand P with a length (P10), F, T, U with a length (U0.1) and CZ",
        "",
    ),
    ("f_drw_table_columns", "Columns (20 middle, 0 right)", ""),
    ("f_drw_table_fault", "Formula", ""),
    (
        "err_drw_table_widths",
        "Give each column its width in mm, 0 for as wide as needed, and left, middle or right: 20 middle, 0 right",
        "",
    ),
    (
        "err_drw_cell_ring",
        "This cell follows itself through its formula",
        "",
    ),
    (
        "err_drw_cell_formula",
        "This formula cannot be read: = with cells (B2), numbers, + - * /, brackets, SUM, COUNT, MIN, MAX",
        "",
    ),
    (
        "err_drw_cell_number",
        "This formula needs a cell that is not a number, or divides by zero",
        "",
    ),
];
