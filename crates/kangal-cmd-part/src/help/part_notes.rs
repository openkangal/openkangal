// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `part_notes`.

use super::{en, Dev, ToolHelp, NONE};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "part_note",
        summary: en("Puts a size, a tolerance frame, a datum, a surface texture or a text on faces of the part, where it can be seen and read in space."),
        when: en("To say on the part itself how exact it must be. Its drawing can take the notes over, and a STEP file (AP242) carries them bound to their faces."),
        steps: &[
            en("Click Note on Faces and choose the kind."),
            en("Select the faces: one round face for a diameter, two faces for a distance, the faces of a pattern for one frame."),
            en("Fill in the tolerance. The window says what is wrong with a frame while you type."),
            en("Press OK. A row of Notes of the Part opens a note again."),
        ],
        inputs: &[
            en("Size: measured on the faces, never typed. Its tolerance is two deviations or a class. On the bore of a hole that has a tolerance the note says the hole's."),
            en("Tolerance Frame: characteristic, value in mm, zone, material modifier and datums. A position of several holes to each other needs no datum, one hole alone does."),
            en("Datum: its letter; the next free one is offered, without I, O and Q."),
            en("More: the plane the note is written in, how far the letters are off, their height, whether it is hidden, whether it stays in the part instead of going into drawings; and for all notes, whether the view shows only those it looks at squarely."),
        ],
        creates: en("A note of the part. It shapes nothing, so nothing is computed again; one undo step."),
        shortcuts: NONE,
        tips: en("The note follows its face. When the face is gone the note turns red and stays where it was; it goes neither into a drawing nor into a STEP file. Orange is a frame that says something it cannot: a letter no datum has, a datum that holds nothing more, a modifier where nothing has a size."),
        dev: Dev {
            code: "commands::part_notes (PartNoteCommand); part_notes::{shown, preview, lines, for_drawing, for_step}; kangal_notes::frame_check::check",
            files: &[
                "crates/kangal-cmd-part/src/commands/part_notes/mod.rs",
                "crates/kangal-cmd-part/src/commands/part_notes/says.rs",
                "crates/kangal-cmd-part/src/commands/part_notes/planes.rs",
                "crates/kangal-model/src/part_notes/mod.rs",
                "crates/kangal-notes/src/frame_check.rs",
            ],
            events: "run; click_sub (faces); set_field f_note_kind, f_note_tolerance, f_note_characteristic; set_field_text f_note_value, f_note_datums, f_note_letter; select_row f_note_list; ok / cancel",
            data: "DocState::notes (kangal_notes::NoteTable)",
            kernel: "kangal_kernel::measure::closest",
            tests: &[
                "crates/kangal-commands/tests/part/session_part_notes_tests.rs::a_size_is_measured_and_follows_the_part",
                "crates/kangal-commands/tests/part/session_part_notes_tests.rs::a_frame_is_checked_against_the_datums_of_the_part",
            ],
            notes: &["docs/design/part-notes.md"],
        },
    },
];
