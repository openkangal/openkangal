// SPDX-License-Identifier: AGPL-3.0-or-later
//! One Program of Kept Paths: its place in the ribbon, texts and icon (docs/
//! design/tool-paths.md): `(key, English, Turkish)`; English only for now.

use crate::commands::joined_program::JoinedProgram;
use crate::registry::icon::{Icon, Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign;

pub(super) fn register(r: &mut Registrar, group: &'static str) {
    r.command(
        Cmd::new("make_joined_program")
            .on(PartDesign)
            .create(|_| Box::<JoinedProgram>::default())
            .order(1528),
    );
    r.item(group, 32, "make_joined_program");
    r.help(crate::help::joined_program::ENTRIES);
    r.icons(ICONS);
    r.strings(TEXT);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("make_joined_program", "One Program of Kept Paths", ""),
    ("prompt_joi", "Click a path to leave it out or take it in; select a body if it is the raw piece", ""),
    ("f_joi_list", "Paths, in the order of the work", ""),
    ("f_joi_list_help", "The order is that of Kept Tool Paths: change it there. Drill Program and Mill Program go together here; a path over a form or on a lathe is written by itself.", ""),
    ("joi_col_in", "In", ""),
    ("joi_col_removed", "Cut away", ""),
    ("joi_alone", "written by itself, not together with others yet", ""),
    ("f_joi_raw", "Raw piece, a body of this part", ""),
    ("f_joi_raw_help", "Select a body that has the form and place of the raw piece, a casting for example. It is seen from above: hollows below its top count as full. Empty: a box as large as the part.", ""),
    ("f_joi_above", "Raw piece above the part", ""),
    ("f_joi_above_help", "So much metal lies on the top of the part before the first step. The highest value told in a path is proposed.", ""),
    ("f_joi_said", "Program", ""),
    ("joi_tools", "Tools: {}", ""),
    ("joi_removed", "{} of the raw piece are cut away, {} stay", ""),
    ("joi_air", "Not proved on a machine: run it in air first. Every step finds the raw piece as the ones before left it. Clamps and the holder of the tool are not looked at.", ""),
    ("joi_deeper", "The paths were made for {} of metal above the part, and {} are told here: the first cut goes so much deeper", ""),
    ("joi_not_made", "{} cannot be made: {}. Open it in Kept Tool Paths, or leave it out here", ""),
    ("joi_other_way", "{} has another zero or another face up than {}: a program is for a part clamped once", ""),
    ("joi_own_body", "The body selected as the raw piece is the part itself: select another one, or empty the row", ""),
    ("joi_none", "No path of Drill Program or Mill Program is in the list", ""),
    ("joi_file", "all steps", ""),
    ("err_joi_wrong", "Something is wrong with a step: nothing was saved", ""),
];

const ICONS: &[Icon] = &[("make_joined_program", JOINED)];

/// Two lists that run together into one sheet.
const JOINED: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.06, 0.16), (0.36, 0.16)]),
    Stroke::Line(Plain, &[(0.06, 0.84), (0.36, 0.84)]),
    Stroke::Line(Accent, &[(0.36, 0.16), (0.48, 0.5), (0.36, 0.84)]),
    Stroke::Line(Accent, &[(0.48, 0.5), (0.58, 0.5)]),
    Stroke::Closed(Plain, &[(0.58, 0.2), (0.94, 0.2), (0.94, 0.8), (0.58, 0.8)]),
];
