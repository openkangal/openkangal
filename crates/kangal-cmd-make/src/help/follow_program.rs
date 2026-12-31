// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: a finished program followed (docs/design/tool-paths.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "make_follow_program",
    summary: en("Reads a finished milling program back from its file and follows it: its way, the ends of the axes, and where tool or holder meet the table, a clamp or the raw piece."),
    when: en("Before a program goes to a machine with three axes, also one that was changed by hand."),
    steps: &[
        en("Open the file of the program."),
        en("Choose each tool in the list and tell its diameter and its holder."),
        en("Tell the raw piece, the top of the table and the clamps, all from the zero of the program."),
        en("Press Follow, read what was found and choose a clash to see where it is."),
        en("Run the program in air first all the same."),
    ],
    inputs: &[
        en("Tools: the diameter is needed. How far the tool is out of the holder and the diameter and length of the holder are needed for the holder and for the end of Z."),
        en("Raw piece, table and clamps: boxes. What is left empty is not looked at, and the window says so."),
        en("Under More: how far the axes reach, and the speed of fast moves. These are kept for the next program."),
    ],
    creates: en("Nothing; the document does not change."),
    shortcuts: NONE,
    tips: en("It understands the words that programs written here use. Any other word is named with its line, and then nothing is followed, for half a program would tell half the truth. Tool and holder are upright cylinders looked at from place to place; how far apart these are is told. Not followed yet: tables and heads that turn, several zeros in one program, raw pieces that are no box, the shape of the machine's head. The time counts no speeding up."),
    dev: Dev {
        code: "commands::follow_program::FollowProgram, commands::follow_told::Say, kangal_paths::follow::{read, follow}, kangal_paths::reader::read_lines",
        files: &[
            "crates/kangal-cmd-make/src/commands/follow_program.rs",
            "crates/kangal-cmd-make/src/commands/follow_told.rs",
            "crates/kangal-paths/src/follow.rs",
            "crates/kangal-paths/src/field.rs",
        ],
        events: "run; press f_fol_open -> FileRequest::Text (row f_fol_program; Session::text_file, or set_field f_fol_program with the text); select f_fol_tools / f_fol_clashes (List); set_field f_fol_across / f_fol_tip / f_fol_out / f_fol_holder / f_fol_high (Length, of the chosen tool), f_fol_raw_x / _y / _z, f_fol_table, f_fol_clamps, f_fol_reach_x / _y / _z (Edit), f_tpa_rapid (Number); press f_fol_follow; read f_fol_said, f_fol_clashes, chart f_tpa_picture; ok keeps the machine / cancel",
        data: "none",
        kernel: "none",
        tests: &[
            "crates/kangal-commands/tests/making/session_follow_program_tests.rs::a_written_program_is_followed_and_a_clamp_is_met",
            "crates/kangal-paths/src/follow/tests.rs::a_program_gives_the_way_it_was_written_from",
            "crates/kangal-paths/src/follow/tests.rs::a_clamp_in_the_way_is_told_with_its_line_and_depth",
            "crates/kangal-paths/src/follow/tests.rs::a_holder_that_comes_down_on_the_piece_is_told",
        ],
        notes: &["docs/design/tool-paths.md"],
    },
}];
