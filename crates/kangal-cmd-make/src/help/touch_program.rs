// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: touching a hole, an edge, a corner (docs/design/
//! touch-program.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "make_touch_program",
    summary: en("Writes a short program with which the machine itself finds a hole, an edge or a corner with a switching ball, and sets the zero by it."),
    when: en("Before the cut, to set the zero on the raw piece or on a hole that is there; after the cut, to measure a hole without taking the part off."),
    steps: &[
        en("Say what is touched: a hole from inside, an edge, or an outer corner."),
        en("Type where it is in the program that comes after, and the diameter of the ball."),
        en("Turn Set the zero off when it is only to be measured."),
        en("Write the program, set the ball by hand as the window says, and start it with a hand on the stop."),
    ],
    inputs: &[
        en("Looks for the metal over: the longest way of each touch. The control stops with an error when nothing is met."),
        en("Under More: speeds of the quick and the slow touch, and how far it goes back between them."),
    ],
    creates: en("A program file in mm. The part stays as it is."),
    shortcuts: NONE,
    tips: en("It is written for one kind of control only: one that reads RS274 with G38.2, numbered parameters and G10 L20. Z is not set, and the way of the ball is not checked against the part: look that nothing is in its way."),
    dev: Dev {
        code: "commands::touch_program::TouchProgram, kangal_paths::touch::Touch",
        files: &[
            "crates/kangal-cmd-make/src/commands/touch_program.rs",
            "crates/kangal-paths/src/touch.rs",
        ],
        events: "run; set_field f_tou_kind / f_tou_side / f_tou_corner / f_tpa_g54 (Choice), f_tou_x / f_tou_y / f_tou_ball / f_tou_reach / f_tou_beside / f_tou_inside / f_tou_back (Length), f_tou_quick / f_tou_slow (Number), f_tou_set (Bool); press f_tpa_write -> FileRequest::Export (nc); ok keeps the settings / cancel",
        data: "none",
        kernel: "none",
        tests: &[
            "crates/kangal-commands/tests/making/session_joined_program_tests.rs::a_touch_program_is_told_for_one_kind_of_control",
            "crates/kangal-paths/src/touch.rs::four_touches_give_the_middle_and_the_size_of_a_hole",
            "crates/kangal-paths/src/touch.rs::a_corner_is_found_from_every_side",
        ],
        notes: &["docs/design/touch-program.md"],
    },
}];
