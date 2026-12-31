// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `part_bodies` that makes the halves of a mould
//! (docs/design/mould-halves.md).

use crate::commands::MouldHalvesCommand;
use crate::registry::{Cmd, FeatureHooks, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("mould_halves")
            .on(PD)
            .create(|_| Box::<MouldHalvesCommand>::default())
            .order(996),
    );
    r.item("tb_bodies", 70, "mould_halves");
    r.feature(FeatureHooks {
        kind: "MouldHalves",
        command: Some("mould_halves"),
        tree_icon: "mould_halves",
    });
    r.help(crate::help::mould_halves::ENTRIES);
    r.strings(TEXT);
}

const TEXT: &[(&str, &str, &str)] = &[
    ("mould_halves", "Mould Halves", ""),
    ("mould_halves_title", "Mould Halves", ""),
    ("prompt_mould_halves", "Select the body to be moulded", ""),
    ("prompt_mould_pull", "Select the direction the cavity goes off along: a line, an edge, an axis or a plane", ""),
    ("prompt_mould_surface", "Select a surface that goes through the whole block", ""),
    ("f_mould_body", "Body", ""),
    ("f_mould_pull", "Pull (z if empty)", ""),
    ("f_mould_flip", "The other way", ""),
    ("f_mould_shrink", "Shrinkage, %", ""),
    ("f_mould_shrink_x", "Shrinkage in x, %", ""),
    ("f_mould_shrink_y", "Shrinkage in y, %", ""),
    ("f_mould_shrink_z", "Shrinkage in z, %", ""),
    (
        "f_mould_shrink_help",
        "Lost length over the length in the mould. The part itself stays as it is: the mould is made larger",
        "",
    ),
    ("f_mould_each", "Own value for each direction", ""),
    ("f_mould_factor", "The mould is", ""),
    ("mould_divide", "The part divided by 1 - shrinkage", ""),
    ("mould_times", "The part times 1 + shrinkage", ""),
    (
        "f_mould_factor_help",
        "Two habits: with 2 % a length of 100 becomes 102.04 or 102.00. Ask how the value of the material is meant",
        "",
    ),
    ("f_mould_walls", "Upright walls", ""),
    ("mould_walls_core", "In the core", ""),
    ("mould_walls_cavity", "In the cavity", ""),
    ("mould_walls_height", "Parted at a height", ""),
    (
        "f_mould_walls_help",
        "Walls along the pull can be made by either half: the parting line runs along their upper end, their lower end or between",
        "",
    ),
    ("f_mould_height", "Height of the line", ""),
    ("f_mould_surface", "Parting surface", ""),
    (
        "f_mould_surface_help",
        "In place of a flat face: a surface drawn for the unscaled part that goes through the whole block, with every opening of the part shut",
        "",
    ),
    ("f_mould_block", "Block", ""),
    ("mould_block_box", "Box", ""),
    ("mould_block_round", "Round", ""),
    ("f_mould_side", "Border at the sides", ""),
    ("f_mould_above", "Border above", ""),
    ("f_mould_below", "Border below", ""),
    ("f_mould_volumes", "Volumes", ""),
    (
        "mould_volumes",
        "cavity {} + core {} + part {} = block {}",
        "",
    ),
    ("f_mould_state", "Note", ""),
    ("err_mould_no_body", "Select the body to be moulded", ""),
    ("err_mould_part", "The body has no closed volume", ""),
    ("err_mould_shrinkage", "The shrinkage must be from 0 to less than 50 %", ""),
    ("err_mould_border", "The block must be larger than the part on every side", ""),
    ("err_mould_height", "The line lies outside the block", ""),
    (
        "err_mould_round",
        "This face stays round only when the shrinkage is the same across it",
        "",
    ),
    (
        "err_mould_undercut",
        "Neither half gets out there: an undercut, which needs a slide or another pull",
        "",
    ),
    (
        "err_mould_line",
        "The part cannot be parted along this line; the other half would have to reach there. Choose another height or a parting surface",
        "",
    ),
    (
        "err_mould_pieces",
        "A half falls apart into several pieces: make the border larger or choose another line",
        "",
    ),
    (
        "err_mould_surface_leans",
        "The parting surface stands along the pull or leans back somewhere: the halves could not slide apart",
        "",
    ),
    (
        "err_mould_surface_short",
        "The parting surface must go through the whole block, without a hole",
        "",
    ),
    (
        "err_mould_sum",
        "The halves and the part are not the block together: no mould is made",
        "",
    ),
];
