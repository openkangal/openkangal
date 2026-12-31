// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `assembly` that drills through the parts of a product
//! (docs/design/product-cuts.md).

use crate::commands::drill::DrillThrough;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Assembly as ASM;

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("asm_drill")
            .on(ASM)
            .create(|_| Box::new(DrillThrough::new())),
    );
    r.item("tb_product_structure", 78, "asm_drill");
    r.help(crate::help::drill::ENTRIES);
    r.strings(TEXT);
}

const TEXT: &[(&str, &str, &str)] = &[
    ("asm_drill", "Drill Through Parts", ""),
    ("asm_drill_title", "Drill Through Parts", ""),
    (
        "prompt_asm_drill",
        "Click a flat face where the hole begins, or a hole to follow through the parts below",
        "",
    ),
    ("f_pcut_on", "Places", ""),
    ("f_pcut_turn", "From the Other End", ""),
    ("f_pcut_screw", "For a screw", ""),
    ("f_pcut_fit", "Fit", ""),
    ("f_pcut_diameter", "Diameter", ""),
    ("f_pcut_tapped", "Thread in the last part", ""),
    ("f_pcut_head", "Seat for the head in the first part", ""),
    ("f_pcut_blind", "Not through the last part", ""),
    ("f_pcut_depth", "Depth in the last part", ""),
    ("f_pcut_parts", "Parts on the way", ""),
    (
        "f_pcut_parts_help",
        "Set Drilled to no for a part that stays whole, or type a diameter of its own; an empty diameter follows the screw again",
        "",
    ),
    ("f_pcut_note", "Note", ""),
    ("f_pcut_files", "Put the holes into the files of the parts", ""),
    (
        "f_pcut_files_help",
        "Every part gets an ordinary hole, in all products that use it. Otherwise only this product has the holes",
        "",
    ),
    ("pcut_col_part", "Part", ""),
    ("pcut_col_cut", "Drilled", ""),
    ("pcut_col_diameter", "Diameter", ""),
    ("pcut_col_way", "From - to", ""),
    ("pcut_yes", "yes", ""),
    ("pcut_no", "no", ""),
    ("pcut_not_met", "not reached", ""),
    ("pcut_note_missed", "A part that is to be drilled is not reached any more", ""),
    (
        "pcut_note_one_part",
        "The thread goes into the last of several parts: with one part there is none",
        "",
    ),
    (
        "pcut_note_grazed",
        "The drill only grazes a part, which is left whole: see the list",
        "",
    ),
    ("note_pcut_in_files", "The holes are now in the files of {}", ""),
    ("asm_cut_missed", "{} is not reached any more", ""),
    ("asm_cut_moved", "{} has moved since it was drilled, and the hole in it with that", ""),
    (
        "err_pcut_pick",
        "Click a flat face or a round hole",
        "",
    ),
    (
        "err_pcut_direction",
        "The holes made in one go run the same way: make this one by itself",
        "",
    ),
    ("err_pcut_no_place", "Click where the hole begins", ""),
    ("err_pcut_no_part", "No part is drilled there", ""),
    (
        "err_pcut_size",
        "A size is not usable: diameters and depths must be more than zero, the seat wider than the hole",
        "",
    ),
    ("err_pcut_yes_no", "Type yes or no", ""),
    ("err_pcut_gone", "This hole is no longer in the product", ""),
    ("err_pcut_missed", "The holes stay in the product: a part is not reached any more", ""),
    ("err_pcut_nothing_left", "The drill would take {} away whole", ""),
    (
        "err_pcut_face",
        "The holes stay in the product: in a part file a hole must begin square on a flat face, and here one does not",
        "",
    ),
    (
        "err_pcut_variant",
        "The holes stay in the product: a component shows a row or a version of its file, which cannot be drilled by itself",
        "",
    ),
    (
        "err_pcut_not_open",
        "The holes stay in the product: the file of a part is not open",
        "",
    ),
    (
        "err_pcut_two_ways",
        "The holes stay in the product: one part is used several times, and not all of them are drilled alike",
        "",
    ),
    (
        "err_pcut_read_only",
        "The holes stay in the product: the file of a part cannot be changed",
        "",
    ),
    (
        "err_pcut_busy",
        "The holes stay in the product: a command is open in one of the parts",
        "",
    ),
    (
        "err_pcut_hole",
        "The holes stay in the product: one of them could not be made in its part",
        "",
    ),
    ("chk_cut_id", "the id {} of a hole of the product is used twice or not below next_id", ""),
    ("chk_cut_values", "the hole {} has no place, no direction or an impossible size", ""),
];
