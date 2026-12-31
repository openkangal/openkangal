// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: programs for a lathe (docs/design/turning-paths.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "make_turning_program",
    summary: en("Writes a program that turns the outside of a round part from a bar: front, rough, finish, grooves, thread, parting off."),
    when: en("For shafts, pins, bushes and flanges made on a lathe with two axes."),
    steps: &[
        en("Select the flat end of the part that looks away from the chuck."),
        en("Tell the bar, the most turns this chuck and part bear, and the insert."),
        en("Press Work out the path, look at the picture and at what is said, and write the program."),
        en("Do the same for the next way of cutting: across the front, rough, finish, grooves, thread, part off."),
        en("Run each program in air first."),
    ],
    inputs: &[
        en("Front: a flat end of the part across its axis. The zero of the program lies there on the axis, Z grows away from the chuck."),
        en("Most turns: there is no usual value and it is not kept; the spindle runs up to it near the axis."),
        en("Trailing and leading edge: the angles of the insert to the axis as it stands. What it cannot reach stays and is told; the way for grooves takes it out with a straight tool."),
        en("Thread outside: pitch, both ends, and how many cuts. It has the usual flanks of 60 degrees."),
        en("Under More: how far past the back the tool goes, how exactly the outline is followed, and the words your control wants."),
    ],
    creates: en("A program file; the document does not change. Each way of cutting is a program of its own."),
    shortcuts: NONE,
    tips: en("What is not round, a flat or a keyway, counts at its largest diameter: mill it afterwards. Only the outside is turned, no bores. The tool is looked at against the part along its whole way, the program is read back and looked at again before it is saved. Chuck, tailstock and holder are not known. For the second end select the other face; the diameter in the chuck must be a finished one then."),
    dev: Dev {
        code: "commands::turning_program::TurningProgram, commands::turning_path, kangal_paths::lathe",
        files: &[
            "crates/kangal-cmd-make/src/commands/turning_program.rs",
            "crates/kangal-cmd-make/src/commands/turning_path.rs",
            "crates/kangal-paths/src/lathe/insert.rs",
            "crates/kangal-paths/src/lathe/passes.rs",
            "crates/kangal-paths/src/lathe/groove.rs",
            "crates/kangal-paths/src/lathe/thread.rs",
            "crates/kangal-paths/src/lathe/words.rs",
        ],
        events: "run; click (SelFilter::Face); set_field f_trn_kind / f_tpa_g54 (Choice), f_trn_bar / f_trn_before / f_trn_nose / f_trn_wide / f_mil_deep / f_trn_left / f_trn_feed / f_trn_pitch / f_trn_from / f_trn_to / f_trn_past / f_trn_clear / f_frm_tolerance (Length), f_trn_behind / f_trn_ahead (Angle), f_trn_most / f_tpa_speed / f_tpa_rapid (Number), f_trn_cuts / f_trn_starts / f_trn_again / f_trn_tool / f_tpa_decimals (Integer), f_trn_even / f_trn_coolant / f_trn_diameter (Bool); press f_frm_compute works the path out, f_tpa_write -> FileRequest::Export (nc); ok keeps the settings / cancel",
        data: "none",
        kernel: "tessellate_within",
        tests: &[
            "crates/kangal-commands/tests/making/session_turning_tests.rs::a_stepped_shaft_is_turned_from_its_bar",
            "crates/kangal-paths/src/lathe/passes.rs::the_depths_of_a_stepped_shaft",
            "crates/kangal-paths/src/lathe/insert.rs::a_groove_keeps_a_triangle_behind_the_insert",
            "crates/kangal-paths/src/lathe/thread.rs::six_cuts_of_a_thread_of_one_and_a_half",
        ],
        notes: &["docs/design/turning-paths.md"],
    },
}];
