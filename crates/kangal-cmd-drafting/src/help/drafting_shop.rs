// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: what a shop reads from a drawing (docs/design/shop-notes.md).

use super::{en, Dev, ToolHelp, NONE};

const NOTES: &[&str] = &["docs/design/shop-notes.md", "docs/format/kdraw.md"];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "drw_hole_note",
        summary: en("Writes all a shop needs of a hole at one spot: how many, thread, diameter, fit, depth, counterbore or countersink."),
        when: en("Instead of a dimension each for the diameter, the thread and the depths of a hole."),
        steps: &[
            en("Click the circle of the hole, or its wall in a section."),
            en("Look at Says; switch off what the drawing is not to say."),
            en("Click where the note goes, or OK."),
        ],
        inputs: &[
            en("How many, Tolerance, Depth, Hole under the thread, Counterbore or countersink: only those the hole has are shown."),
            en("Class of the thread: typed, written after the thread (M8 - 6H)."),
            en("More: THRU for a through hole, the counterbore first, a line of your own at the end."),
        ],
        creates: en("A note of the view on a leader to the rim of the hole, one undo step."),
        shortcuts: NONE,
        tips: en("The note says what the hole feature says and follows it: after Update an M8 made M10 reads M10 with its new core hole and depths, and Check Dimensions lists it as changed. A hole that no hole feature made, as in an imported part, gives its diameter and number only. Replicate Note puts the note of another hole with that hole's own data."),
        dev: Dev {
            code: "commands::hole_note::HoleNoteTool, drawing_hole::{at, HoleSpec, refresh}, drawing_generate::holes_of",
            files: &["crates/kangal-cmd-drafting/src/commands/hole_note.rs", "crates/kangal-drafting/src/drawing_hole/mod.rs", "crates/kangal-drafting/src/drawing_hole/find.rs", "crates/kangal-model/src/drawing_generate/holes.rs"],
            events: "run, drawing_point, set_field, set_text, ok",
            data: "AnnotKind::HoleNote, drawing_source::Resolved::holes",
            kernel: "",
            tests: &["crates/kangal-commands/tests/drafting/session_drawing_shop_tests.rs::a_hole_note_follows_the_hole", "crates/kangal-drafting/src/drawing_hole/mod.rs::the_words_of_a_note_are_the_data_of_the_hole"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "drw_part_notes",
        summary: en("Takes the notes on the faces of the part into the views that show them: sizes, tolerance frames, datums, surface textures and texts."),
        when: en("When the part says already how exact it must be, and the drawing should say the same."),
        steps: &[
            en("Click Notes of the Part. Every note not on the drawing yet stands in a row with its view."),
            en("Click a row and untick Take this one to leave it out."),
            en("Press OK and drag the notes into place."),
        ],
        inputs: &[
            en("A size goes into a view it lies flat in, a flat face into one that sees it as an edge, a round face into the view from its end, else from its side."),
        ],
        creates: en("Notes of the views, one undo step. What they say comes from the part and follows it after Update; only their place is the drawing's."),
        shortcuts: NONE,
        tips: en("A note whose face is gone or that was deleted in the part is lost here too: Check Dimensions lists it. A frame drawn here by hand is checked against the datums of the drawing, one of the part against those of the part."),
        dev: Dev {
            code: "commands::part_notes::PartNotesTool, drawing_part_notes::{best_view, refresh}, part_notes::for_drawing",
            files: &["crates/kangal-cmd-drafting/src/commands/part_notes.rs", "crates/kangal-drafting/src/drawing_part_notes.rs", "crates/kangal-model/src/part_notes/hand_over.rs"],
            events: "run, select_row, set_field, ok",
            data: "GdtNote with Attach::Part, drawing_source::Resolved::notes",
            kernel: "",
            tests: &["crates/kangal-commands/tests/drafting/session_part_notes_drawn_tests.rs::a_drawing_takes_the_notes_of_its_part", "crates/kangal-drafting/src/drawing_part_notes.rs::a_size_lies_in_the_sheet_and_a_face_is_seen_as_an_edge"],
            notes: &["docs/design/part-notes.md"],
        },
    },
    ToolHelp {
        id: "drw_check_dimensions",
        summary: en("Lists what has no size, what has two, typed values that hide the true ones, and what changed since somebody last looked."),
        when: en("Before a drawing goes to the shop, and after the part has changed."),
        steps: &[
            en("Choose a row: it is marked on the sheet. Next goes on."),
            en("Given elsewhere: the size is in a note or a standard, so it is not asked for again."),
            en("Confirm the new value: the change was meant."),
            en("OK keeps what was ticked and confirmed."),
        ],
        inputs: &[
            en("Found: lost dimensions first, then changed and typed ones, then missing sizes and sizes given twice."),
            en("Given elsewhere: what was ticked, to take back."),
        ],
        creates: en("Nothing on the sheet; the ticks and confirmations are kept in the drawing, one undo step."),
        shortcuts: NONE,
        tips: en("Sizes are counted over all views of a part that show it square, so a width in the front view is not asked for in the view from above. Edges square to the view, centres and rounds are looked at; curves and slanted views are not. A dimension in brackets counts for nothing, so it closes no chain. On the screen a typed value that differs from the part has a dotted line under it; it is not printed."),
        dev: Dev {
            code: "commands::drawing_check::CheckTool, drawing_check::check",
            files: &["crates/kangal-cmd-drafting/src/commands/drawing_check.rs", "crates/kangal-drafting/src/drawing_check/mod.rs", "crates/kangal-drafting/src/drawing_check/gather.rs", "crates/kangal-drafting/src/drawing_check/levels.rs"],
            events: "run, set_field, press, drawing_point, ok",
            data: "Drawing::given, Dimension::was",
            kernel: "",
            tests: &["crates/kangal-commands/tests/drafting/session_drawing_shop_tests.rs::the_check_names_the_size_that_is_missing", "crates/kangal-drafting/src/drawing_check/gather.rs::the_one_size_missing_is_named_and_closed_when_given"],
            notes: NOTES,
        },
    },
];
