// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: one program of several kept paths (docs/design/tool-paths.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "make_joined_program",
    summary: en("Writes one program of several tool paths kept with the part, in the order you gave them, and shows what each step finds of the raw piece."),
    when: en("When a part is drilled and milled in one clamping and the machine is to do it all with one file."),
    steps: &[
        en("Keep each path with the part in Drill Program and Mill Program, all with the same face up and the same zero."),
        en("Put them in order in Kept Tool Paths, then click One Program of Kept Paths."),
        en("Click a row to leave a path out or take it in again."),
        en("Select a body as the raw piece, or say how much metal lies above the part."),
        en("Read what each step cuts away and what is said of the path, then write the program and run it in air first."),
    ],
    inputs: &[
        en("Raw piece: a box as large as the part, or a body of the part that has its form."),
        en("Under More: number of the first tool and the words your control wants. Heights, speeds and coolant are those of each path."),
    ],
    creates: en("A program file. The part and its kept paths stay as they are."),
    shortcuts: NONE,
    tips: en("The order is yours; it is not chosen or changed here. A tool that is used again keeps its number. Nothing is written while a path is out of date, a tool goes into the part, or a rapid move goes through metal the steps before left. Paths over a form and on a lathe are written by themselves."),
    dev: Dev {
        code: "commands::joined_program::JoinedProgram, commands::kept_work::made, kangal_paths::steps::Raw",
        files: &[
            "crates/kangal-cmd-make/src/commands/joined_program.rs",
            "crates/kangal-cmd-make/src/commands/kept_work.rs",
            "crates/kangal-paths/src/steps.rs",
        ],
        events: "run; click (SelFilter::Body); select f_joi_list (List: a click leaves a path out or takes it in); set_field f_joi_raw (Slot { filled: None } empties it), f_joi_above (Length), f_tpa_rapid (Number), f_tpa_tool / f_tpa_decimals (Integer), f_tpa_g54 (Choice), f_tpa_lengths / f_tpa_cycles / f_tpa_returns / f_tpa_inches / f_tpa_numbered (Bool); set_field_text f_tpa_first / f_tpa_last; press f_tpa_write -> FileRequest::Export (nc); ok / cancel",
        data: "none: it reads DocState::shop (ShopNotes::paths)",
        kernel: "tessellate_within, extents::along",
        tests: &[
            "crates/kangal-commands/tests/making/session_joined_program_tests.rs::two_kept_paths_become_one_program",
            "crates/kangal-paths/src/steps.rs::a_step_finds_what_the_one_before_left",
        ],
        notes: &["docs/design/tool-paths.md"],
    },
}];
