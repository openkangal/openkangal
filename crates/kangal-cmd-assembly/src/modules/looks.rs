// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `assembly` about the ways of looking at a product that
//! are kept with it: Exploded View in Steps (docs/design/taking-apart.md) and
//! kept sections (docs/design/assembly.md, "Kept sections").

use crate::commands::taking_apart::TakingApart;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Assembly as ASM;

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("asm_taking_apart")
            .on(ASM)
            .create(|_| Box::new(TakingApart::new())),
    );
    r.item("tb_space_analysis", 36, "asm_taking_apart");
    r.help(crate::help::looks::ENTRIES);
    r.strings(TEXT);
}

const TEXT: &[(&str, &str, &str)] = &[
    ("asm_taking_apart", "Exploded View in Steps", ""),
    ("asm_taking_apart_title", "Exploded View in Steps", ""),
    (
        "prompt_asm_apart",
        "Find an order, add a step, or play the steps",
        "",
    ),
    (
        "prompt_asm_apart_parts",
        "Select the parts that go in this step; one selected again goes out",
        "",
    ),
    ("f_apart_kept", "Exploded views", ""),
    ("f_apart_name", "Name", ""),
    ("f_apart_find", "Find the Order", ""),
    ("f_apart_time", "Time", ""),
    ("f_apart_play", "Take Apart", ""),
    ("f_apart_together", "Put Together", ""),
    ("f_apart_pause", "Pause", ""),
    ("f_apart_told", "Note", ""),
    ("f_apart_steps", "Steps", ""),
    ("f_apart_add", "Add a Step", ""),
    ("f_apart_parts", "Parts", ""),
    ("f_apart_axis", "Direction", ""),
    ("f_apart_element", "Or along an element", ""),
    ("f_apart_by", "Distance", ""),
    ("f_apart_turn", "Other Way", ""),
    ("f_apart_seconds", "Seconds", ""),
    ("f_apart_up", "Step Up", ""),
    ("f_apart_drop", "Remove Step", ""),
    ("f_apart_paths", "Show the paths", ""),
    (
        "f_apart_gap",
        "Gap left between parts, 0: by itself",
        "",
    ),
    ("f_apart_angle", "Turn", ""),
    ("f_apart_way", "Find a Way Out", ""),
    (
        "f_apart_contact",
        "Overlap a way out lets through, 0: by itself",
        "",
    ),
    (
        "apart_way_found",
        "Way out found. Steps: {}. Parts that overlap by no more than {} count as touching",
        "",
    ),
    (
        "apart_way_none",
        "No way out was found within {} s. That does not prove that there is none",
        "",
    ),
    (
        "apart_way_within",
        "Not looked for: where the step begins the parts overlap by more than {} with: {}",
        "",
    ),
    (
        "apart_way_clear",
        "The parts already stand clear of all others",
        "",
    ),
    (
        "err_apart_way_parts",
        "Select the parts of the step that are to come out",
        "",
    ),
    (
        "err_apart_way_nothing",
        "A way out needs a part with a body, and another one beside it",
        "",
    ),
    ("f_apart_new", "New Exploded View", ""),
    ("f_apart_delete", "Delete This One", ""),
    ("apart_no_parts", "no parts yet", ""),
    ("apart_found", "Steps found: {}", ""),
    (
        "apart_locked",
        "These parts lock each other on every straight way: {}. Add a step for one of them and press Find a Way Out, or move it by hand",
        "",
    ),
    ("apart_gone", "Parts of the steps that are gone: {}", ""),
    ("apart_still", "In no step: {}", ""),
    (
        "err_apart_too_many",
        "More than 300 parts: put them into sub-products, each is taken as one part",
        "",
    ),
    (
        "err_apart_nothing",
        "An order needs two parts with a body",
        "",
    ),
    ("err_apart_stopped", "Stopped before an order was found", ""),
    // Sectioning.
    ("f_sec_kept", "Kept sections", ""),
    ("f_sec_name", "Name", ""),
    ("f_sec_keep", "Keep This Section", ""),
    ("f_sec_delete", "Delete This Section", ""),
    ("f_sec_slice", "Only a slice, 0: all behind", ""),
    ("f_sec_over", "Parts overlap here", ""),
    ("f_sec_renewal", "Picture of the cut", ""),
    ("asm_sec_follows", "Follows plane and parts", ""),
    ("asm_sec_on_click", "Made anew on a click", ""),
    ("asm_sec_held", "Held", ""),
    ("f_sec_anew", "Make Anew", ""),
    ("asm_sec_says_held", "held", ""),
    ("asm_sec_says_old", "out of date", ""),
    ("asm_sec_says_current", "up to date", ""),
    ("asm_sec_over", "Overlap", ""),
    (
        "asm_sec_not_kept",
        "The new section was not kept: OK keeps it",
        "",
    ),
];
