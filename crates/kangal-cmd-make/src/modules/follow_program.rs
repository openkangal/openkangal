// SPDX-License-Identifier: AGPL-3.0-or-later
//! Follow a Program: its place, texts and icon (docs/design/tool-paths.md):
//! `(key, English, Turkish)`; English only for now.

use crate::commands::follow_program::FollowProgram;
use crate::registry::icon::{Icon, Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign;

pub(super) fn register(r: &mut Registrar, group: &'static str) {
    r.command(
        Cmd::new("make_follow_program")
            .on(PartDesign)
            .create(|_| Box::<FollowProgram>::default())
            .order(1528),
    );
    r.item(group, 40, "make_follow_program");
    r.help(crate::help::follow_program::ENTRIES);
    r.icons(ICONS);
    r.strings(TEXT);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("make_follow_program", "Follow a Program", ""),
    ("prompt_fol_open", "Open the file of a milling program", ""),
    ("prompt_fol_tell", "Tell the tools, the raw piece, the table and the clamps, then press Follow", ""),
    ("prompt_fol_done", "Choose a clash to see where it is", ""),
    ("f_fol_open", "Open a program...", ""),
    ("f_fol_open_help", "The file as it goes to the machine. Words that are not known are named with their line, and nothing is followed then.", ""),
    ("f_fol_file", "File", ""),
    ("f_fol_program", "Text of the program", ""),
    ("f_fol_tools", "Tools of the program", ""),
    ("f_fol_tools_help", "Choose one and tell its sizes below. A diameter is filled in when the program was written here and names it; look whether it is right.", ""),
    ("f_fol_across", "Diameter", ""),
    ("f_fol_tip", "Height of the point or rounding", ""),
    ("f_fol_tip_help", "From the tip up to where the tool has its whole width: the point of a drill, half the diameter of a ball. 0: flat.", ""),
    ("f_fol_out", "Out of the holder", ""),
    ("f_fol_out_help", "The holder is an upright cylinder that begins so far above the tip. Without its three sizes it is not looked at.", ""),
    ("f_fol_holder", "Diameter of the holder", ""),
    ("f_fol_high", "Length of the holder, up to the spindle", ""),
    ("f_fol_raw_x", "Raw piece in X, from and to, mm", ""),
    ("f_fol_raw_y", "Raw piece in Y, from and to, mm", ""),
    ("f_fol_raw_z", "Raw piece in Z, from and to, mm", ""),
    ("f_fol_raw_help", "Two numbers with a blank between them, from the zero of the program: 0 100. Leave all three empty to follow without a raw piece.", ""),
    ("f_fol_table", "Top of the table at Z, mm", ""),
    ("f_fol_table_help", "From the zero of the program, so mostly below 0. Empty: the table is not looked at.", ""),
    ("f_fol_clamps", "Clamps, mm", ""),
    ("f_fol_clamps_help", "Each a box of six numbers from the zero of the program: X from and to, Y from and to, Z from and to. A semicolon between two: 90 120 30 50 -20 10; -20 5 30 50 -20 10", ""),
    ("f_fol_follow", "Follow", ""),
    ("f_fol_said", "What was found", ""),
    ("f_fol_clashes", "Clashes", ""),
    ("f_fol_clashes_help", "One row for each tool and each thing it meets: the first line, the deepest place and in how many lines.", ""),
    ("f_fol_reach_x", "The tip reaches in X, from and to, mm", ""),
    ("f_fol_reach_y", "The tip reaches in Y, from and to, mm", ""),
    ("f_fol_reach_z", "The spindle reaches in Z, from and to, mm", ""),
    ("f_fol_reach_help", "From the zero of the program as the piece is clamped. Empty: the end of this axis is not looked at.", ""),
    ("f_fol_reach_z_help", "Where the end of the spindle can stand, from the zero of the program. It stands above the tip by what the tool is out of the holder and the length of the holder; both are needed. Empty: not looked at.", ""),
    ("fol_read", "{} moves, {} tools", ""),
    ("fol_unread", "Not followed: {} lines are not understood", ""),
    ("fol_line", "Line {}: {}", ""),
    ("fol_word", "{} is not known", ""),
    ("fol_arc", "the start and the end of the arc are not equally far from its centre", ""),
    ("fol_lacks", "the word {} is missing", ""),
    ("fol_more", "and more", ""),
    ("fol_empty", "Nothing moves in this file", ""),
    ("fol_turns", "Line {} turns the table. Only programs for three axes are followed so far", ""),
    ("fol_zeros", "Line {} changes to another zero. Only programs with one zero are followed so far", ""),
    ("fol_place", "Line {} cuts before the program has told X, Y and Z", ""),
    ("fol_no_size", "Tell the diameter of tool {}", ""),
    ("fol_around", "The tip goes in X from {} to {}, in Y from {} to {}, in Z from {} to {}", ""),
    ("fol_removed", "About {} of the raw piece are cut away", ""),
    ("fol_none", "Nothing meets of what was told, looked at every {}", ""),
    ("fol_some", "CLASHES: {}, see the list", ""),
    ("fol_no_holder", "Not looked at: the holder of {} and with it the end of axis Z, its sizes are not told", ""),
    ("fol_no_raw", "Not looked at: the raw piece, it is not told", ""),
    ("fol_no_table", "Not looked at: the table, its height is not told", ""),
    ("fol_no_clamps", "Not looked at: clamps, none are told", ""),
    ("fol_no_reach", "Not looked at: the ends of the axes that are not told, see More", ""),
    ("fol_blind", "Not looked at: {} fast moves after a change of tool, before the program tells a height", ""),
    ("fol_never", "Not known here: the head of the machine above the holder, a shank thicker than the cutter, and the way to and from the change of tools. Run it in air first", ""),
    ("fol_untold", "tell it", ""),
    ("fol_col_tool", "Tool", ""),
    ("fol_col_remark", "In the program", ""),
    ("fol_col_line", "Line", ""),
    ("fol_col_who", "What", ""),
    ("fol_col_what", "Meets", ""),
    ("fol_col_deep", "Deep", ""),
    ("fol_col_place", "Tip at X Y Z, mm", ""),
    ("fol_col_lines", "Lines", ""),
    ("fol_holder_of", "Holder of T{}", ""),
    ("fol_reach", "the end of axis {}", ""),
    ("fol_table", "the table", ""),
    ("fol_clamp", "clamp {}", ""),
    ("fol_raw", "the raw piece", ""),
    ("fol_fast", "metal, in a fast move", ""),
    ("fol_series_raw", "Raw piece", ""),
    ("fol_series_clamps", "Clamps", ""),
    ("fol_series_hits", "Clashes", ""),
    ("err_fol_none", "Open a program first", ""),
    ("err_fol_span", "Type two numbers with a blank between them, the smaller one first", ""),
    ("err_fol_raw", "Tell the raw piece in X, Y and Z, or leave all three empty", ""),
    ("err_fol_table", "Type one number for the height of the table", ""),
    ("err_fol_clamps", "Type six numbers for each clamp: X from and to, Y from and to, Z from and to; a semicolon between two clamps", ""),
];

const ICONS: &[Icon] = &[("make_follow_program", FOLLOW)];

/// A tool in its holder over a way that passes a clamp.
const FOLLOW: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.16, 0.06), (0.52, 0.06), (0.52, 0.28), (0.16, 0.28)],
    ),
    Stroke::Closed(
        Accent,
        &[(0.27, 0.28), (0.41, 0.28), (0.41, 0.6), (0.27, 0.6)],
    ),
    Stroke::Line(Accent, &[(0.06, 0.72), (0.62, 0.72), (0.62, 0.5)]),
    Stroke::Closed(
        Plain,
        &[(0.72, 0.4), (0.94, 0.4), (0.94, 0.72), (0.72, 0.72)],
    ),
    Stroke::Line(Plain, &[(0.06, 0.92), (0.94, 0.92)]),
];
