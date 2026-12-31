// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `quick_joining`: the middle of two faces, axis system on axis
//! system and copies with their constraints (docs/design/quick-joining.md).

use crate::commands::asm_constraints::ConstraintDialog;
use crate::commands::asm_copy::CopyWithConstraints;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Assembly as ASM;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("asm_middle")
            .on(ASM)
            .create(|_| Box::new(ConstraintDialog::middle())),
    );
    r.command(
        Cmd::new("asm_frame")
            .on(ASM)
            .create(|_| Box::new(ConstraintDialog::frame())),
    );
    r.command(
        Cmd::new("asm_copy_constraints")
            .on(ASM)
            .create(|_| Box::new(CopyWithConstraints::default())),
    );
    r.item("tb_constraints", 42, "asm_middle");
    r.item("tb_constraints", 44, "asm_frame");
    r.item("tb_constraints", 46, "asm_copy_constraints");
    r.strings(TEXT);
    r.help(crate::help::quick_joining::ENTRIES);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("asm_middle", "Middle Constraint", ""),
    ("asm_middle_title", "Middle Constraint", ""),
    ("asm_frame", "Axis System Constraint", ""),
    ("asm_frame_title", "Axis System Constraint", ""),
    ("prompt_asm_frame", "Select an axis system of a part in the tree", ""),
    ("prompt_asm_other_face", "Select the other face of the same component", ""),
    ("f_asm_second_face", "Its other face", ""),
    ("f_asm_first_face", "Other face of the first (optional)", ""),
    ("err_asm_middle_types", "The middle lies between two planar faces; a face, an axis, an edge or a point can lie on it.", ""),
    ("err_asm_middle_two", "The two faces must belong to the same component.", ""),
    ("err_asm_middle_face", "Select the other face the middle is taken to.", ""),
    ("err_asm_frame_types", "Select two axis systems of parts, in the tree.", ""),
    ("err_asm_seat_angle", "These cones open at different angles: they do not seat in one another.", ""),
    ("err_asm_seat_reach", "The faces are too short or too far apart to touch where they would seat.", ""),
    ("asm_copy_constraints", "Copy with Constraints", ""),
    ("asm_copy_constraints_title", "Copy with Constraints", ""),
    ("prompt_asm_copy_components", "Select the components to copy, then a row of the list", ""),
    ("prompt_asm_copy_partner", "Select what the copy is held to in place of the element marked, or keep the same", ""),
    ("f_asm_copy_components", "Components", ""),
    ("f_asm_copy_partners", "Held to", ""),
    ("f_asm_copy_same", "Keep the Same", ""),
    ("f_asm_copy_again", "And another copy after OK", ""),
    ("asm_copy_to", "Now on", ""),
    ("asm_copy_kept", "The same:", ""),
    ("err_asm_copy_kind", "This constraint needs an element of the same kind as before.", ""),
    ("note_asm_copy_same", "{} copied, held to the same elements: the copies lie where the originals are", ""),
    ("f_manip_linkage", "What is tied to it moves along", ""),
];
