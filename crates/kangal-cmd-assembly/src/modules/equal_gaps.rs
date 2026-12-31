// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `assembly` about components in a row with equal gaps
//! (docs/design/assembly.md, "Equal Gaps").

use crate::commands::asm_equal_gaps::Gaps;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Assembly as ASM;

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("asm_equal_gaps")
            .on(ASM)
            .create(|_| Box::new(Gaps::new())),
    );
    r.item("tb_move", 60, "asm_equal_gaps");
    r.help(crate::help::equal_gaps::ENTRIES);
    r.strings(TEXT);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("asm_equal_gaps", "Equal Gaps", ""),
    ("asm_equal_gaps_title", "Equal Gaps", ""),
    ("prompt_asm_gap", "Select three or more components; the first and the last one stay", ""),
    ("prompt_asm_gap_element", "Select an edge, an axis or a flat face that gives the direction", ""),
    ("f_asm_gap_components", "Components", ""),
    ("f_asm_gap_axis", "Along", ""),
    ("f_asm_gap_element", "Along an element", ""),
    ("f_asm_gap_gap", "Gap", ""),
    ("f_asm_gap_told", "Note", ""),
    ("asm_gap_held_row", "Held", ""),
    ("asm_gap_held", "The components marked Held are fixed, constrained or in a joint: nothing moves", ""),
    ("asm_gap_overlap", "There is not room enough: the components overlap", ""),
    ("err_asm_gap_three", "Select three components or more", ""),
    ("err_asm_gap_shape", "A component is hidden, not loaded or empty: its size is not known", ""),
    ("err_asm_gap_held", "A component between the ends is fixed, constrained or in a joint: take it out of the list or free it", ""),
];
