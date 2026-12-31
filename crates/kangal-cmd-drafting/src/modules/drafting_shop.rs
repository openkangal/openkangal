// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `drafting` about what a shop reads from a drawing
//! (docs/design/shop-notes.md): notes of holes, the check of the dimensions,
//! and the rows for the lines and words of dimensions.

use crate::commands::drawing_check::CheckTool;
use crate::commands::hole_note::HoleNoteTool;
use crate::commands::part_notes::PartNotesTool;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Drafting as DRW;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("drw_hole_note")
            .on(DRW)
            .create(|_| Box::<HoleNoteTool>::default()),
    );
    r.command(
        Cmd::new("drw_check_dimensions")
            .on(DRW)
            .create(|_| Box::<CheckTool>::default()),
    );
    r.command(
        Cmd::new("drw_part_notes")
            .on(DRW)
            .create(|_| Box::<PartNotesTool>::default()),
    );
    r.item("tb_drw_annotations", 35, "drw_hole_note");
    r.item("tb_drw_annotations", 36, "drw_part_notes");
    r.item("tb_drw_dimensions", 200, "drw_check_dimensions");
    r.help(crate::help::drafting_shop::ENTRIES);
    r.strings(TEXT);
}

const TEXT: &[(&str, &str, &str)] = &[
    ("drw_part_notes", "Notes of the Part", ""),
    (
        "prompt_drw_part_notes",
        "Click a row to leave a note out; OK puts the others into their views",
        "",
    ),
    ("f_drw_part_notes", "Notes to take over", ""),
    ("f_drw_part_note_take", "Take this one", ""),
    ("f_drw_part_notes_unseen", "Shown by no view", ""),
    (
        "err_drw_no_part_notes",
        "The parts shown have no notes that are not on the drawing already: Note on Faces makes them in the part",
        "",
    ),
    (
        "err_drw_part_notes_unseen",
        "No view shows the notes of the part: a size must lie in the sheet, a face must be seen as an edge",
        "",
    ),
    ("err_drw_part_notes_none", "Take one note at least", ""),
    (
        "err_drw_note_of_part",
        "This note says what the part says: change it there with Note on Faces",
        "",
    ),
    ("f_drw_gdt_wrong", "Check", ""),
    ("drw_check_frame", "{}: {}", ""),
    ("gdt_wrong_datum_missing", "This characteristic needs a datum", ""),
    (
        "gdt_wrong_one_needs_datum",
        "One feature alone has no place without a datum; several placed to each other may do without",
        "",
    ),
    ("gdt_wrong_datum_unlawful", "This characteristic takes no datum, or not so many", ""),
    ("gdt_wrong_unknown_letter", "No datum has the letter {}", ""),
    ("gdt_wrong_twice", "Datum {} is named twice", ""),
    (
        "gdt_wrong_modifier",
        "A material modifier needs a feature with a size, and this one has none or its characteristic takes none",
        "",
    ),
    (
        "gdt_wrong_datum_modifier",
        "Datum {} has no size, so it takes no material modifier",
        "",
    ),
    ("gdt_wrong_round_zone", "The zone of this characteristic is no cylinder", ""),
    ("gdt_wrong_value", "The tolerance must be a number above 0", ""),
    (
        "gdt_wrong_modifier_unsure",
        "A material modifier here is not allowed by every standard: ask who makes the part",
        "",
    ),
    ("gdt_wrong_adds_nothing", "Datum {} holds nothing the ones before do not", ""),
    ("gdt_wrong_not_held", "The datums leave the place open: one is missing", ""),
    ("drw_hole_note", "Hole Note", ""),
    (
        "prompt_drw_hole_note",
        "Click a hole, from above or from the side",
        "",
    ),
    ("f_drw_hole_picked", "Hole", ""),
    ("f_drw_hole_says", "Says", ""),
    ("f_drw_hole_from", "Taken from", ""),
    (
        "info_drw_hole_measured",
        "The view: this part has no hole feature here, so only the diameter is known",
        "",
    ),
    ("f_drw_hole_class", "Class of the thread (6H)", ""),
    ("f_drw_hole_count", "How many", ""),
    ("f_drw_hole_tolerance", "Tolerance", ""),
    ("f_drw_hole_depth", "Depth", ""),
    ("f_drw_hole_core", "Hole under the thread", ""),
    ("f_drw_hole_head", "Counterbore or countersink", ""),
    ("f_drw_hole_through", "THRU for a through hole", ""),
    ("f_drw_hole_head_first", "Counterbore first", ""),
    ("f_drw_hole_after", "Line at the end", ""),
    ("err_drw_hole_pick", "Click a hole first", ""),
    (
        "err_drw_hole_none",
        "This edge belongs to no hole: click the circle of one, or its wall in a section",
        "",
    ),
    ("f_drw_hole_lists", "Lists", ""),
    ("drw_holes_places", "Place and diameter", ""),
    ("drw_holes_details", "All of each hole", ""),
    ("drw_holes_kinds", "One row for each kind", ""),
    ("drw_check_dimensions", "Check Dimensions", ""),
    (
        "prompt_drw_check",
        "Choose a row to see it on the sheet; a click on a dimension goes to its row",
        "",
    ),
    ("prompt_drw_check_none", "There is nothing to look at", ""),
    (
        "info_drw_check_none",
        "Every place and every round has its size, once",
        "",
    ),
    ("f_drw_check_list", "Found", ""),
    ("f_drw_check_next", "Next", ""),
    ("f_drw_check_tick", "Given elsewhere", ""),
    ("f_drw_check_confirm", "Confirm the new value", ""),
    ("f_drw_check_confirm_all", "Confirm all new values", ""),
    ("f_drw_check_given", "Given elsewhere", ""),
    ("f_drw_check_back", "Ask for it again", ""),
    ("drw_check_lost", "{}: its edge is gone", ""),
    ("drw_check_changed", "{} was {}", ""),
    ("drw_check_typed", "{} is typed, measured is {}", ""),
    (
        "drw_check_typed_row",
        "{} is typed in place of the values",
        "",
    ),
    (
        "drw_check_no_place",
        "{}: this edge has no size ({} from the others)",
        "",
    ),
    (
        "drw_check_no_place_point",
        "{}: this point has no size ({} from the others)",
        "",
    ),
    (
        "drw_check_no_size",
        "{}: {} round(s) of R{} without a size",
        "",
    ),
    ("drw_check_twice", "One too many: {}", ""),
    ("drw_check_off", "{} do not add up: {} mm off", ""),
    (
        "drw_check_unseen",
        "{} hangs on a line that is not seen",
        "",
    ),
    (
        "drw_check_apart",
        "{} measures between parts this view shows moved apart: no size of the product",
        "",
    ),
    ("drw_check_given_radius", "R{}", ""),
    ("drw_check_given_place", "{} along {}", ""),
    (
        "note_drw_typed",
        "{} typed value(s) differ from the part",
        "",
    ),
    ("drw_screen_was", "was {}", ""),
    ("f_drw_dim_round_at", "On a round", ""),
    ("drw_round_itself", "The round itself", ""),
    ("drw_round_side", "The side I click", ""),
    ("drw_round_corner", "The corner it rounds off", ""),
    (
        "err_drw_dim_corner",
        "This round does not lie between two straight edges that meet",
        "",
    ),
    ("f_drw_dim_above", "Text above", ""),
    ("f_drw_dim_count_like", "Count others like it (4x)", ""),
    ("f_drw_dim_one_unit", "Without the second unit", ""),
    ("f_drw_dim_slanted", "Slanted extension lines", ""),
    ("f_drw_dim_slant", "Slant", ""),
    ("f_drw_dim_extension", "Extension lines", ""),
    ("drw_extension_both", "Both", ""),
    ("drw_extension_second", "The second only", ""),
    ("drw_extension_first", "The first only", ""),
    ("drw_extension_none", "None", ""),
    ("f_drw_dim_beside", "Text beside, on a leader", ""),
    ("f_drw_dim_radius_line", "Line of the radius", ""),
    ("drw_radius_auto", "As the text stands", ""),
    ("drw_radius_centre", "From the centre", ""),
    ("drw_radius_arrow", "Only the arrow", ""),
    ("drw_radius_kinked", "With a kink", ""),
    ("f_drw_words_decimals", "Decimals", ""),
    ("f_drw_words_zeros", "Zeros at the end", ""),
    ("f_drw_words_comma", "Comma as decimal sign", ""),
    ("f_drw_words_inches", "Inches too, in brackets", ""),
    ("f_drw_words_inch_decimals", "Decimals of inches", ""),
    ("f_drw_words_arrow", "Arrow of dimensions", ""),
    ("f_drw_words_gap", "Gap before extension lines", ""),
    ("f_drw_words_overrun", "Extension lines past the arrow", ""),
    (
        "err_drw_words",
        "The gap and the overrun of extension lines go from 0 to 50 mm",
        "",
    ),
];
