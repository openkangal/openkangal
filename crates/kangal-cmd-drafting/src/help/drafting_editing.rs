// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: dimensions interrupted and moved, notes made again, points
//! in a table (docs/design/drafting.md, sections 15 and 16).

use super::{en, Dev, ToolHelp, NONE};

const NOTES: &[&str] = &["docs/design/drafting.md", "docs/format/kdraw.md"];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "drw_dim_interrupt",
        summary: en("Takes a stretch out of an extension line of a dimension."),
        when: en("When an extension line runs through a text, an arrow or another dimension."),
        steps: &[
            en("Click the extension line where the interruption begins."),
            en("Click where it ends. The stretch goes at once; go on with the next, or OK."),
        ],
        inputs: &[
            en("Dimension: the one worked on; a click on a line of another takes that one."),
            en("Interruptions: those the dimension has. A click on one draws the line whole again."),
        ],
        creates: en("The line with its gap, one undo step each."),
        shortcuts: NONE,
        tips: en("The gap keeps its distance from the measured point, so it stays where it is when the dimension or the part moves."),
        dev: Dev {
            code: "commands::dim_interrupt::InterruptDim, drawing_dim_gaps::interrupted",
            files: &["crates/kangal-cmd-drafting/src/commands/dim_interrupt.rs"],
            events: "run, drawing_point, set_field, ok",
            data: "Dimension::gaps (DimGap)",
            kernel: "",
            tests: &["crates/kangal-commands/tests/drafting/session_drawing_editing_tests.rs::an_extension_line_is_interrupted_and_made_whole"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "drw_dim_reroute",
        summary: en("Lets a placed dimension measure other edges or points."),
        when: en("When a dimension has lost its edge, or measures the wrong one, and its text and tolerance are to stay."),
        steps: &[
            en("Click the dimension."),
            en("Click the edges or points it is to measure, as when it was made. It moves as soon as it has all it takes; a length of one line needs OK or a click on empty paper."),
        ],
        inputs: &[
            en("Dimension: the one that is moved."),
            en("Elements picked: how many so far."),
        ],
        creates: en("The same dimension over its new edges, one undo step. Place, text, tolerance and format stay; the value follows."),
        shortcuts: NONE,
        tips: en("It stays the kind it is: a radius takes a round edge, an angle two lines. In a view that looks at the part aslant lengths and angles are refused. A dimension made by Generate Dimensions counts as placed by hand from then on."),
        dev: Dev {
            code: "commands::dim_reroute::Reroute",
            files: &["crates/kangal-cmd-drafting/src/commands/dim_reroute.rs", "crates/kangal-cmd-drafting/src/commands/drawing_dims.rs"],
            events: "run, drawing_point, set_field, ok",
            data: "Dimension::refs",
            kernel: "",
            tests: &["crates/kangal-commands/tests/drafting/session_drawing_editing_tests.rs::a_dimension_goes_to_other_edges_and_keeps_its_text"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "drw_note_replicate",
        summary: en("Puts a placed text, balloon or symbol on further edges."),
        when: en("For the same note on many edges, and for a text with links that serves as a template."),
        steps: &[
            en("Select the note, or click it after the command starts."),
            en("Click each edge that gets the same. OK ends."),
        ],
        inputs: &[
            en("Note: a text with or without a leader, balloon, roughness, weld symbol, datum target or coordinates."),
            en("Made: how many so far."),
        ],
        creates: en("A note per click, each one undo step, as far from its edge as the first."),
        shortcuts: NONE,
        tips: en("A text takes the values of its <name>s from the part of the view it is put in. Balloons and datum targets take the next number."),
        dev: Dev {
            code: "commands::note_copies::ReplicateNote",
            files: &["crates/kangal-cmd-drafting/src/commands/note_copies.rs"],
            events: "run, drawing_point, set_field, ok",
            data: "drawing_annot::Annotation",
            kernel: "",
            tests: &["crates/kangal-commands/tests/drafting/session_drawing_editing_tests.rs::a_linked_text_and_a_balloon_are_put_on_further_edges"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "drw_point_table",
        summary: en("Lists the coordinates of points of a view in a table."),
        when: en("For profiles and cut-outs given by their corners."),
        steps: &[
            en("Click the points in the order they are to be listed. A point clicked again is taken out."),
            en("Click OK. The table stands beside the view and is dragged like any other."),
        ],
        inputs: &[
            en("Points: how many are picked."),
            en("Origin: where they are measured from; empty, the origin of the model. Click the box, then a point."),
        ],
        creates: en("A table with Point, X and Y, and the labels P1, P2 beside the points, one undo step."),
        shortcuts: NONE,
        tips: en("Update finds the points again when the part changes."),
        dev: Dev {
            code: "commands::point_table::PointTableTool, drawing_points",
            files: &["crates/kangal-cmd-drafting/src/commands/point_table.rs", "crates/kangal-drafting/src/drawing_points.rs"],
            events: "run, drawing_point, set_field, ok",
            data: "TableContent::Points (PointRow)",
            kernel: "",
            tests: &["crates/kangal-commands/tests/drafting/session_drawing_editing_tests.rs::points_of_a_plate_are_listed_from_an_origin"],
            notes: NOTES,
        },
    },
];
