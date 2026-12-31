// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `product_features`: rows of components and mirrored components that
//! follow (docs/design/product-features.md).

use crate::commands::asm_free::SetFree;
use crate::commands::asm_multi::MultiInstantiation;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Assembly as ASM;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("asm_row_edit")
            .on(ASM)
            .create(|_| Box::new(MultiInstantiation::edit())),
    );
    r.command(
        Cmd::new("asm_set_free")
            .on(ASM)
            .create(|_| Box::new(SetFree)),
    );
    r.item("tb_product_structure", 95, "asm_set_free");
    r.strings(TEXT);
    r.help(crate::help::product_features::ENTRIES);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("asm_row_edit", "Edit Pattern", ""),
    ("asm_row_edit_title", "Edit Pattern", ""),
    ("prompt_asm_row_edit", "Change the pattern, then press OK", ""),
    ("asm_set_free", "Set Free", ""),
    ("asm_set_free_title", "Set Free", ""),
    ("prompt_asm_set_free", "Select a copy of a pattern or a mirrored component", ""),
    ("note_asm_set_free", "{} set free: no pattern or symmetry moves it any more", ""),
    ("err_row_no_copy", "Select a copy of a pattern or a mirrored component: the others are free already.", ""),
    ("f_asm_mi_keep", "Keep as a pattern in the tree", ""),
    ("f_asm_mi_left_out", "Places left out", ""),
    ("err_row_places", "Write the places by their numbers: 3, 5; in rows and columns 3/2 is the third of the second row.", ""),
    ("err_row_pick", "Select a pattern in the tree.", ""),
    ("err_row_twin", "A mirrored component has no values: move its original, set it free or delete the symmetry.", ""),
    ("err_row_of_copy", "One of the components is a copy or an image that follows another: take the original, or set it free.", ""),
    ("err_row_part_gone", "The part with the pattern is not there or not open.", ""),
    ("err_row_original_gone", "The pattern no longer has the hole the original sits in: the copies stay where they are.", ""),
    ("err_twin_not_own", "The part is no longer its own mirror image: make a mirrored part of it.", ""),
    ("err_twin_of_twin", "One of the components is a mirrored one that follows: mirror its original, or set it free.", ""),
    ("note_asm_row_lost", "Copies were taken away with their constraints: {}", ""),
    ("chk_product_feature", "{} does not hold together", ""),
    ("kin_part_row", "This part is a copy that goes with its original: set it free to give it a joint", ""),
    ("f_reuse_follow", "Follow the pattern", ""),
    ("asm_sym_moved", "The same part, moved only", ""),
    ("asm_sym_moved_row", "no mirror image", ""),
    ("f_asm_sym_follow", "Follow the originals", ""),
    ("f_asm_sym_names", "Name of a mirrored part", ""),
];
