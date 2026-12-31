// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `hole_list`.

use super::{en, Dev, ToolHelp, NONE};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "hole_list",
        summary: en("Lists the holes and tapped holes of the part, equal ones in one row with their count, and shows them by a click. Keeps the part's own threads and the play of printed holes."),
        when: en("To check which holes a part has before it is made: a hole that differs from the others stands in a row of its own. To type a thread that is in no table."),
        steps: &[
            en("Click Holes and Threads. The rows give count, kind, diameter, depth, thread, recess and tolerance."),
            en("Click a row: its holes are selected in the view. Click it again to see them one after the other."),
            en("Press OK (Enter) to keep a changed play or thread table, Cancel (Esc) to leave them."),
        ],
        inputs: &[
            en("Kind: Hole for those of the Hole command, with what was chosen for them; Round opening for any other round hole, drawn or in a solid that was read, by what its faces measure. Copies of patterns count."),
            en("Play of Printed Holes: what a printer makes holes too small by, once for the whole part. Every hole without a thread, a tolerance or a taper, and every recess, is cut this much wider; the values of the holes stay as typed. 0 switches it off. The same row is under More of Hole."),
            en("Threads of This Part: one thread to a line, name; major diameter; pitch; tap drill; angle of the flanks (60 or 55). The tap drill may be empty: then it is the major diameter less the pitch. Hole offers them by name while its thread standard is None. They are saved with the part."),
        ],
        creates: en("Nothing by itself. A changed play cuts all holes again, one undo step."),
        shortcuts: NONE,
        tips: en("A round in the corner of a pocket is no hole: at least three quarters of the round must be there. Two holes in line with a gap between them count as two. A wrong line of the thread table is told by its number, and OK waits until it is right."),
        dev: Dev {
            code: "commands::hole_list (HoleListCommand); hole_list::hole_list; thread::{read_own, own_table}; hole::play",
            files: &[
                "crates/kangal-cmd-part/src/commands/hole_list.rs",
                "crates/kangal-model/src/hole_list.rs",
                "crates/kangal-model/src/thread/own.rs",
                "crates/kangal-model/src/doc/hole_more.rs",
            ],
            events: "run; list_rows f_hl_list; select_row; set_field f_hole_play (Length); set_field_text f_hl_own; ok / cancel",
            data: "DocState::hole_rules (HoleRules { play, threads: Vec<OwnThread> })",
            kernel: "kangal_kernel::extents::faces_along, kangal_kernel::measure::face_properties",
            tests: &[
                "crates/kangal-commands/tests/part/session_hole_extras_tests.rs::six_clicks_make_six_holes_in_one_row",
                "crates/kangal-commands/tests/part/session_hole_extras_tests.rs::the_play_of_the_part_widens_every_hole",
                "crates/kangal-model/src/thread/own.rs::rows_are_read_written_and_given_to_a_hole",
            ],
            notes: &["docs/design/hole-extras.md"],
        },
    },
];
