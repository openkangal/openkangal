// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `hole_list`: Holes and Threads of Part Design, and the words of the
//! extras of Hole and Thread/Tap (docs/design/hole-extras.md).

use crate::commands::hole_list::HoleListCommand;
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("hole_list")
            .on(PD)
            .create(|cx| Box::new(HoleListCommand::new(cx)))
            .order(949),
    );
    r.item("tb_dress_up", 99, "hole_list");
    r.strings(TEXT);
    r.icons(&[("hole_list", ICON)]);
    r.help(crate::help::hole_list::ENTRIES);
}

/// Two holes and the lines that tell of them.
const ICON: &[Stroke] = &[
    Stroke::Circle(Accent, (0.22, 0.28), 0.14),
    Stroke::Circle(Accent, (0.22, 0.72), 0.14),
    Stroke::Line(Plain, &[(0.46, 0.2), (0.94, 0.2)]),
    Stroke::Line(Plain, &[(0.46, 0.36), (0.8, 0.36)]),
    Stroke::Line(Plain, &[(0.46, 0.64), (0.94, 0.64)]),
    Stroke::Line(Plain, &[(0.46, 0.8), (0.8, 0.8)]),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("hole_list", "Holes and Threads", ""),
    ("hole_list_title", "Holes and Threads", ""),
    ("prompt_hole_list", "Click a row to show its holes; click it again for one after the other", ""),
    ("f_hl_list", "Holes of the Part", ""),
    ("f_hl_count", "Holes in All", ""),
    ("f_hl_own", "Threads of This Part", ""),
    ("f_hl_columns", "One to a line", ""),
    ("f_hl_state", "Note", ""),
    ("hl_through", "through", ""),
    ("hl_opening", "Round opening", ""),
    ("hl_col_count", "Count", ""),
    ("hl_col_kind", "Kind", ""),
    ("hl_col_diameter", "Diameter", ""),
    ("hl_col_depth", "Depth", ""),
    ("hl_col_thread", "Thread", ""),
    ("hl_col_head", "Recess", ""),
    ("hl_col_fit", "Tolerance", ""),
    ("err_own_thread_name", "A thread needs a name that no other row has: see the line", ""),
    ("err_own_thread_number", "This is no number, or the diameter or the pitch is missing: see the line", ""),
    ("err_own_thread_pitch", "The pitch must be above 0 and below half the diameter: see the line", ""),
    ("err_own_thread_form", "The flanks stand at 60 or 55 degrees: type one of them or nothing", ""),
    ("err_own_thread_drill", "The tap drill must lie between the thread's core and its pitch diameter: see the line", ""),
    // Hole
    ("f_hole_many", "Several holes by clicks", ""),
    ("f_hole_count", "Holes", ""),
    ("err_hole_other_face", "All holes of one feature lie on one face: press OK and start another Hole for that face", ""),
    ("f_hole_flat_on", "Clear the Ground Flat", ""),
    ("f_hole_flat", "Diameter of the Flat", ""),
    ("err_hole_flat_diameter", "The flat must be wider than the hole and its head", ""),
    ("err_hole_flat_ground", "There is no material round the hole to clear flat", ""),
    ("err_hole_flat_outward", "The hole runs out of the material here, so there is no ground to clear: change Reverse", ""),
    ("f_hole_under", "Head under the Face by", ""),
    ("err_hole_under", "The head lies under the face by 0 or more", ""),
    ("f_hole_far", "Recess at the Far End", ""),
    ("hf_none", "None", ""),
    ("hf_bore", "Counterbored", ""),
    ("hf_sink", "Countersunk", ""),
    ("f_hole_far_diameter", "Far End: Diameter", ""),
    ("f_hole_far_depth", "Far End: Depth", ""),
    ("f_hole_far_angle", "Far End: Angle", ""),
    ("err_hole_far_blind", "A blind hole has no far end: choose Up to next, Up to last or another limit, or no recess there", ""),
    ("err_hole_far_diameter", "The recess at the far end must be wider than the hole", ""),
    ("err_hole_far_depth", "The recess at the far end must be deeper than 0 and leave material between it and the head", ""),
    ("f_hole_play", "Play of Printed Holes (Whole Part)", ""),
    ("f_hole_play_sum", "Cut at", ""),
    ("f_thread_own", "Thread of This Part", ""),
    ("thread_own_none", "None (typed values)", ""),
    ("f_thread_gauge", "Gauge Plane from the End", ""),
    ("ts_pipe_taper", "Pipe, Taper 1 in 16", ""),
    // Thread/Tap
    ("f_thread_tap_more", "More Faces", ""),
    ("prompt_thread_tap_more", "Select more faces for the same thread; one selected again is taken out", ""),
    ("err_thread_tap_other_size", "The faces of one thread are all holes or all shafts, of one diameter", ""),
    ("err_thread_tap_no_end_face", "This face has no flat end square to its axis for the thread to start at", ""),
];
