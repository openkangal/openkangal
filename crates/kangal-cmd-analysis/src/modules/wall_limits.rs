// SPDX-License-Identifier: AGPL-3.0-or-later
//! Limits through a Wall (docs/design/wall-limits.md).

use crate::commands::results::Limits;
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

const ID: &str = "ana_wall_limits";

pub(super) fn register(r: &mut Registrar) {
    r.command(Cmd::new(ID).on(ANA).create(|_| Box::new(Limits::default())));
    r.item("tb_ana_solution", 80, ID);
    r.strings(TEXT);
    r.help(crate::help::wall_limits::ENTRIES);
    r.icons(&[(ID, ICON)]);
}

/// A wall, the stress through it and the line it may not pass.
const ICON: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.3, 0.06), (0.3, 0.94)]),
    Stroke::Line(Plain, &[(0.7, 0.06), (0.7, 0.94)]),
    Stroke::Line(Accent, &[(0.3, 0.78), (0.4, 0.62), (0.7, 0.4)]),
    Stroke::Line(Plain, &[(0.06, 0.24), (0.94, 0.24)]),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    (ID, "Limits through a Wall", ""),
    ("prompt_wall_limits", "Click a face to lay a line through the wall there, or an edge for several, then OK", ""),
    ("prompt_wall_file", "Choose the file with your limits; Save an Example writes one to fill in", ""),
    ("f_wall_file", "Limits of", ""),
    ("wall_no_file", "No file chosen", ""),
    ("f_wall_open", "Choose the File...", ""),
    ("f_wall_example", "Save an Example...", ""),
    ("f_wall_fault", "The file", ""),
    ("f_wall_case", "Kind of case", ""),
    ("f_wall_loads", "Studies that go in", ""),
    ("f_wall_counts", "It goes in", ""),
    ("f_wall_group", "Its name in the sums", ""),
    ("f_wall_secondary", "Its loads are warmth or forced ways", ""),
    ("f_wall_empty", "The state without loads counts for ranges", ""),
    ("f_wall_lines", "Lines", ""),
    ("f_wall_at_change", "At a change of shape", ""),
    ("f_wall_add", "Add the Line", ""),
    ("f_wall_remove", "Remove the Line", ""),
    ("f_wall_on_edge", "Lines along an edge", ""),
    ("f_wall_verdict", "Result", ""),
    ("f_wall_table", "Checks, the fullest first", ""),
    ("f_wall_parts", "Parts of the stress", ""),
    ("f_wall_by", "How", ""),
    ("f_wall_notes", "Look at", ""),
    ("wall_primary", "must be borne", ""),
    ("wall_secondary", "warmth or forced ways", ""),
    ("wall_not_counted", "left out", ""),
    ("wall_at_change", "change of shape", ""),
    ("wall_at_start", "start", ""),
    ("wall_at_end", "end", ""),
    ("wall_col_study", "Study", ""),
    ("wall_col_group", "Name in the sums", ""),
    ("wall_col_kind", "Loads", ""),
    ("wall_col_line", "Line", ""),
    ("wall_col_thick", "Length", ""),
    ("wall_col_from", "Start", ""),
    ("wall_col_place", "Place", ""),
    ("wall_col_check", "Check", ""),
    ("wall_col_sum", "Loads", ""),
    ("wall_col_end", "At", ""),
    ("wall_col_value", "Stress", ""),
    ("wall_col_limit", "Limit", ""),
    ("wall_col_share", "Used", ""),
    ("wall_col_grow", "Loads may grow by", ""),
    ("wall_col_load", "Loads", ""),
    ("wall_col_bent_start", "With bending, start", ""),
    ("wall_col_bent_end", "With bending, end", ""),
    ("wall_col_peak_start", "Peak, start", ""),
    ("wall_col_peak_end", "Peak, end", ""),
    ("wall_col_warm", "Temperature", ""),
    ("wall_holds", "Every check holds: {} % used by {} at line {}", ""),
    ("wall_too_much", "Too much: {} % used by {} at line {}", ""),
    ("wall_by_mises", "One number: von Mises stress.", ""),
    ("wall_by_shear", "One number: the largest principal stress less the smallest.", ""),
    ("wall_by_strict", "Bending counts for the two stresses in the wall and the two shears through it.", ""),
    ("wall_by_all", "Bending counts for all six components.", ""),
    ("wall_no_check", "no check of the file applies here", ""),
    ("wall_missing", "No study has the name {} in the sums: it counts as nothing", ""),
    ("wall_not_checked", "Not checked: how far the stress at a change of shape reaches along the wall, repeats (a Fatigue study does that), and every place without a line.", ""),
    ("wall_note_widens", "the stress along the axis is split on a cut that gets wider outwards", ""),
    ("wall_doubt_axis", "it does not lie in a plane through the axis, so it is taken as one through a flat wall", ""),
    ("wall_doubt_thick", "the wall is thick for a split into mean and bending: look for the load at which it gives way with a Nonlinear Static study", ""),
    ("wall_doubt_square", "there is shear at its ends, where a free side has none: the line is not square to the wall, or the elements are too large", ""),
    ("wall_doubt_material", "the studies have different materials here; the strength is that of the first", ""),
    ("err_wall_no_study", "No study goes in: choose one in the list and tick that it goes in", ""),
    ("err_wall_adds_up", "Only static and combined studies can be added up", ""),
    ("err_wall_solve", "A study that goes in has no solution that is up to date: press Compute", ""),
    ("err_wall_long", "This file is too long for a file of limits", ""),
];
