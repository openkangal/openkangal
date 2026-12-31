// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: views of products and parts (docs/design/drawing-parts.md).

use super::{en, Dev, ToolHelp, NONE};

const NOTES: &[&str] = &["docs/design/drawing-parts.md", "docs/format/kdraw.md"];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "drw_edge_line",
        summary: en("Leaves single edges of a view out, or draws them thin, dashed or with two dots."),
        when: en("To tidy a picture: an edge that only confuses, a contour that is not of the piece."),
        steps: &[
            en("Click the edges; one clicked again is let go."),
            en("Choose how they are drawn."),
            en("OK."),
        ],
        inputs: &[
            en("Edges: how many are clicked."),
            en("Drawn: not at all, thin, dashed, with two dots, or by itself as every other edge."),
            en("All edges of the view as before first: takes back what was chosen in the selected view, or the one clicked last."),
        ],
        creates: en("A rule of the view for each edge, one undo step."),
        shortcuts: NONE,
        tips: en("The rule follows its edge when the part changes, as a dimension does. Dimensions of an edge that is not drawn stay. For a whole part of a product use the list of parts in View Properties."),
        dev: Dev {
            code: "commands::edge_line::EdgeLine, view_rules::{draw_edge, follow_edges}",
            files: &["crates/kangal-cmd-drafting/src/commands/edge_line.rs", "crates/kangal-drafting/src/view_rules.rs"],
            events: "run, drawing_point, set_field, ok",
            data: "View::look.edges (EdgeRule), CachedEdge::pen",
            kernel: "",
            tests: &["crates/kangal-commands/tests/drafting/session_drawing_parts_tests.rs::an_edge_that_is_not_drawn_keeps_its_dimension"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "drw_view_to_sheet",
        summary: en("Puts a view, or a copy of it, on another sheet with its dimensions, notes and tables."),
        when: en("When a sheet is too full."),
        steps: &[
            en("Click the view."),
            en("Choose the sheet, or A new sheet."),
            en("OK. That sheet becomes the active one."),
        ],
        inputs: &[
            en("Sheet: one of the others, or a new one like the sheet the view is on."),
            en("A copy: the view stays and a second one is made."),
            en("With the views made from it: projections, sections and details of the view go along."),
        ],
        creates: en("The view on the other sheet at the same place, one undo step."),
        shortcuts: NONE,
        tips: en("A view on another sheet than the one it is made from is no longer kept in line with it. Its name then says the sheet of the other, and the letter at the cut line the sheet of the section: A (2). A bill of material stays where it is."),
        dev: Dev {
            code: "commands::view_to_sheet::ViewToSheet, Drawing::send_views",
            files: &["crates/kangal-cmd-drafting/src/commands/view_to_sheet.rs", "crates/kangal-drafting/src/view_move.rs"],
            events: "run, click, set_field, ok",
            data: "DrawingSheet::views, DrawingSheet::tables",
            kernel: "",
            tests: &["crates/kangal-commands/tests/drafting/session_drawing_parts_tests.rs::a_section_goes_to_a_sheet_of_its_own"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "drw_bend_table",
        summary: en("Lists the bends of an unfolded view beside it and numbers them at their lines."),
        when: en("For the person at the press: direction, angle, inner radius and length of each bend."),
        steps: &[
            en("Click the unfolded view; the only one on the sheet is taken by itself."),
            en("OK."),
        ],
        inputs: &[en("View: an Unfolded View of a sheet metal part.")],
        creates: en("A table beside the view, one undo step."),
        shortcuts: NONE,
        tips: en("The numbers are those of the bends of the part, not yet the order they are bent in. Update brings the rows up to date."),
        dev: Dev {
            code: "commands::bend_table::BendTable, bend_rows",
            files: &["crates/kangal-cmd-drafting/src/commands/bend_table.rs", "crates/kangal-drafting/src/bend_rows.rs"],
            events: "run, click, ok",
            data: "TableContent::Bends (BendRow)",
            kernel: "",
            tests: &["crates/kangal-commands/tests/drafting/session_drawing_unfolded_tests.rs::the_bends_are_listed_and_numbered"],
            notes: NOTES,
        },
    },
];
