// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: programs for a milling machine (docs/design/tool-paths.md).

use super::{en, Dev, ToolHelp, NONE};

const NOTES: &[&str] = &["docs/design/tool-paths.md"];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "make_drill_program",
        summary: en("Writes a program that drills the Hole features of a face, a drill for each diameter, then its counterbores, countersinks and threads, on a short way from hole to hole."),
        when: en("When a part with many holes goes to a milling machine or a router."),
        steps: &[
            en("Select the face that lies up on the machine. Its holes are listed by diameter and depth."),
            en("Click rows you do not want."),
            en("Say how to drill, and the speed and feed of your drills."),
            en("Look at the picture, then write the program."),
            en("Run it in air above the part first."),
        ],
        inputs: &[
            en("Zero of the program: a corner, the middle, or the origin of a sketch on the face; Z is the top of the part."),
            en("Own Steps: lists of steps for kinds of holes, such as M8: centre 4, drill, tap. The column Steps names the list each hole takes. They are kept for the next time and with the path; changing them later changes no kept path."),
            en("Under More: tip of the drill, how depths are told, heights, and the words your control wants."),
        ],
        creates: en("A program file. With Keep with the part on, the face and the values of the window are kept in the part (one undo step); its shape does not change. Left-hand threads and tapered holes are left out, and the window says so."),
        shortcuts: NONE,
        tips: en("Every program is read back and compared with the path before it is saved, and nothing is saved when the drill would go into the part. It knows nothing of clamps and of the holder of the tool."),
        dev: Dev {
            code: "commands::drill_program::DrillProgram, commands::{clamped, program}, kangal_paths::{holes, words, reader, clear}",
            files: &[
                "crates/kangal-cmd-make/src/commands/drill_program.rs",
                "crates/kangal-cmd-make/src/commands/drill_program/own_steps.rs",
                "crates/kangal-cmd-make/src/commands/hole_stages.rs",
                "crates/kangal-cmd-make/src/commands/hole_steps.rs",
                "crates/kangal-cmd-make/src/commands/clamped.rs",
                "crates/kangal-cmd-make/src/commands/program.rs",
                "crates/kangal-paths/src/holes.rs",
                "crates/kangal-paths/src/words.rs",
                "crates/kangal-paths/src/reader.rs",
            ],
            events: "run; click (SelFilter::Face); select f_dri_holes (List); set_field f_tpa_zero / f_dri_cycle / f_dri_to / f_dri_from (Choice), f_tpa_speed / f_dri_feed / f_dri_peck / f_dri_wait / f_dri_tapping (Number), f_dri_tops / f_dri_threads (Bool), f_dri_tip (Angle), f_dri_out / f_tpa_travel / f_tpa_start (Length); f_tpa_keep (Bool); set_field_text f_tpa_name, f_dri_steps; press f_tpa_write -> FileRequest::Export (nc); ok keeps the settings and the path / cancel",
            data: "DocState::shop (ShopNotes::paths)",
            kernel: "tessellate_within, extents::along",
            tests: &[
                "crates/kangal-commands/tests/making/session_hole_steps_tests.rs::ten_holes_of_two_kinds_get_their_own_steps",
                "crates/kangal-commands/tests/making/session_tool_path_tests.rs::holes_become_a_program_that_reads_back",
                "crates/kangal-commands/tests/making/session_tool_path_tests.rs::tops_and_threads_follow_the_drills",
                "crates/kangal-paths/src/holes.rs::every_hole_is_made_once_on_a_short_way",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "make_mill_program",
        summary: en("Writes a program that mills round the outline of a flat face, along its openings, clears a pocket down to it, or cuts the top flat."),
        when: en("For plates and flat parts with straight walls."),
        steps: &[
            en("Select the face: the top of a plate, or the floor of a pocket."),
            en("Say what is cut and give the cutter, its speed and its feed."),
            en("Look at the picture and at what is said of the path, then write the program."),
            en("Run it in air above the part first."),
        ],
        inputs: &[
            en("Between rings: how far the rings of a pocket lie apart. The most that leaves no strips is told when it is too much."),
            en("Under More: what is left at walls and floor, metal above the part, heights, and the words your control wants."),
        ],
        creates: en("A program file. With Keep with the part on, the face and the values of the window are kept in the part (one undo step); its shape does not change."),
        shortcuts: NONE,
        tips: en("The rings follow the border at an even distance. In corners the cutter meets more metal: choose depth and feed for its full width. Nothing is saved when the cutter would go into the part. Bridges hold the piece at the end of an outline; without them hold it in another way."),
        dev: Dev {
            code: "commands::mill_program::MillProgram, commands::{clamped, program}, kangal_paths::{offset, mill, cutting, words, reader, clear}",
            files: &[
                "crates/kangal-cmd-make/src/commands/mill_program.rs",
                "crates/kangal-paths/src/offset.rs",
                "crates/kangal-paths/src/mill.rs",
                "crates/kangal-paths/src/cutting.rs",
                "crates/kangal-model/src/flat_outline.rs",
            ],
            events: "run; click (SelFilter::Face); set_field f_mil_kind / f_mil_metal / f_tpa_zero (Choice), f_mil_cutter / f_mil_feed / f_mil_deep / f_mil_out / f_mil_extra / f_mil_floor / f_mil_raw / f_mil_before / f_mil_lead / f_mil_bridge_wide / f_mil_bridge_high (Length), f_mil_teeth / f_mil_bridges (Integer), f_tpa_speed / f_mil_side / f_mil_down (Number), f_mil_entry (Choice), f_mil_angle (Angle), f_mil_climb (Bool); f_tpa_keep (Bool); set_field_text f_tpa_name; press f_tpa_write -> FileRequest::Export (nc); ok keeps the settings and the path / cancel",
            data: "DocState::shop (ShopNotes::paths)",
            kernel: "tessellate_within, extents::{along, faces_along}",
            tests: &[
                "crates/kangal-commands/tests/making/session_tool_path_tests.rs::a_pocket_keeps_out_of_its_island",
                "crates/kangal-paths/src/offset.rs::two_rooms_with_a_narrow_door_come_apart",
                "crates/kangal-paths/src/mill.rs::rings_leave_nothing_but_the_corners",
                "crates/kangal-paths/src/facing.rs::the_whole_top_is_cut_and_nothing_below",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "make_path_list",
        summary: en("Lists the tool paths kept with the part, in the order of the work, and tells which are out of date."),
        when: en("When a part goes to the machine again, or changed since its programs were written."),
        steps: &[
            en("Click Kept Tool Paths."),
            en("Look at the state of each: up to date, out of date, or its face is gone."),
            en("Choose one and press Open: its window opens with its face and its values. OK keeps it for the part as it is now; Write the program writes it anew."),
            en("Earlier and Later change the order, Take away removes a path."),
        ],
        inputs: &[],
        creates: en("Nothing in the shape. Each change of the list is one undo step."),
        shortcuts: NONE,
        tips: en("A path is out of date as soon as the body of its face or a hole told in the part is another, also where the path does not go. Each window writes its path as a program of its own; One Program of Kept Paths writes several together. A path over a form or on a lathe is kept once it is worked out and stays out of the part; after Open press Work out the path."),
        dev: Dev {
            code: "commands::path_list::PathList, commands::kept_path::{state, open, Besides, Keeping}, shop_notes::KeptPath",
            files: &[
                "crates/kangal-cmd-make/src/commands/path_list.rs",
                "crates/kangal-cmd-make/src/commands/kept_path.rs",
                "crates/kangal-model/src/shop_notes.rs",
            ],
            events: "run; select f_pal_list (List); press f_pal_open (starts the command of the path), f_pal_earlier, f_pal_later, f_pal_away; ok / cancel",
            data: "DocState::shop (ShopNotes::paths)",
            kernel: "none",
            tests: &[
                "crates/kangal-commands/tests/making/session_tool_path_tests.rs::a_kept_path_is_marked_when_the_part_changed",
            ],
            notes: NOTES,
        },
    },
];
