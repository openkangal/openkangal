// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: broken, limited and opened views, slope, taper and curve
//! dimensions, title blocks and tables from files
//! (docs/design/drawing-views.md).

use super::{en, Dev, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-drafting/src/drawing_shape.rs",
    "crates/kangal-drafting/src/drawing_cut.rs",
    "crates/kangal-drafting/src/drawing_template.rs",
    "crates/kangal-drafting/src/drafting_symbols/slope.rs",
    "crates/kangal-kernel/src/hlr/broken_out.rs",
    "crates/kangal-cmd-drafting/src/commands/region_rows.rs",
    "crates/kangal-cmd-drafting/src/modules/drafting_views.rs",
];

const NOTES: &[&str] = &["docs/design/drawing-views.md", "docs/format/kdraw.md"];

const TESTS: &[&str] = &[
    "crates/kangal-commands/tests/drafting/session_drawing_views_tests.rs::a_broken_shaft_keeps_its_true_lengths",
    "crates/kangal-commands/tests/drafting/session_drawing_views_tests.rs::a_housing_is_limited_opened_and_cut_through_its_holes",
    "crates/kangal-commands/tests/drafting/session_drawing_sheets_tests.rs::a_title_block_and_a_table_come_from_files",
];

const fn dev(code: &'static str, data: &'static str) -> Dev {
    Dev {
        code,
        files: FILES,
        events: "run, click, set_field, set_field_text, drawing_point, import_file, ok",
        data,
        kernel: "hlr::project, hlr::section, hlr::broken_out",
        tests: TESTS,
        notes: NOTES,
    }
}

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "drw_unfolded_view",
        summary: en("Puts the flat pattern of a sheet metal part on the sheet, with its bend lines."),
        when: en("For the drawing the blank is cut and bent from."),
        steps: &[
            en("Click Unfolded View. The last open part with sheet metal is chosen."),
            en("Click OK."),
        ],
        inputs: &[
            en("Source: the part. From the other side: the flat pattern seen from below, up and down exchanged."),
            en("Turned by, Scale, Fit the sheet and what the view shows: as in a Front View."),
        ],
        creates: en("A view, one undo step. Every bend has its middle line with UP or DOWN, the angle and the inner radius. Views made from it show the flat pattern too."),
        shortcuts: NONE,
        tips: en("Holes and pads made after the last sheet metal feature are not in the flat pattern. Generate Dimensions passes this view over: the part's own dimensions are those of the folded shape."),
        dev: Dev {
            code: "commands::drawing_views::ViewCommand (Which::Unfolded), sheet_metal::flat_source",
            files: &[
                "crates/kangal-cmd-drafting/src/commands/drawing_views/make.rs",
                "crates/kangal-model/src/sheet_metal/flat_drawing.rs",
            ],
            events: "run, click, set_field, ok",
            data: "View::look.unfolded; ViewCache::marks (CachedMarkKind::Bend)",
            kernel: "sheet::SheetPart::flat_pattern, hlr::project",
            tests: &["crates/kangal-commands/tests/drafting/session_drawing_unfolded_tests.rs::a_bent_bracket_is_drawn_flat_with_its_bends"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "drw_break_view",
        summary: en("Takes stretches out of a view of a long part, so it fits the sheet at a readable scale."),
        when: en("For shafts, profiles and tubes much longer than wide."),
        steps: &[
            en("Click Broken View and select the view."),
            en("Click where the break begins and where it ends. Two more clicks make another break."),
            en("Click OK."),
        ],
        inputs: &[
            en("Take out: of the width or of the height. From and To: the stretch, in model mm of the view."),
            en("Breaks: those the view has; a click on one puts the piece back."),
            en("Under More: Gap on paper (4 mm), Break line (zigzag, wavy, straight, none), Views in line too: the views above, below or beside it are broken alike."),
            en("Also under More, for a part that lies aslant: Turned by, the angle of the direction it is broken along, or Along an Edge, then a click on an edge. All breaks of a view have the same direction."),
        ],
        creates: en("The view with its pieces moved together, one undo step. Dimensions across a break show the true length."),
        shortcuts: NONE,
        tips: en("Nothing is lost: take the breaks out of the list and the whole view is back, with its dimensions."),
        dev: dev("commands::view_breaks::BreakView, drafting_symbols::Fold", "View::shape (drawing_shape::ViewBreak)"),
    },
    ToolHelp {
        id: "drw_limit_view",
        summary: en("Shows only a part of a view: a half, what is inside a circle or inside a drawn outline."),
        when: en("For symmetrical parts drawn by half, and for partial views of one detail of a large part."),
        steps: &[
            en("Click Limit View and select the view."),
            en("Half: choose the side to keep and click a hole or round body on the axis, then OK."),
            en("Circle: click its centre and a point of it. Drawn outline: click its points and the first one again."),
        ],
        inputs: &[
            en("Show: whole view, half, circle or drawn outline, with the sizes of each."),
            en("Under More: Draw the edge, and its Break line."),
        ],
        creates: en("The view limited, one undo step. A half view ends on its axis; the others end on a thin break line."),
        shortcuts: NONE,
        tips: en("A dimension to a point that is no longer shown is drawn half: one arrow, its line ending past the edge, its value the whole length."),
        dev: dev("commands::view_limit::RegionCommand::limit", "View::shape (drawing_shape::Limit, Region)"),
    },
    ToolHelp {
        id: "drw_breakout_view",
        summary: en("Cuts a part open inside an outline of a view, down to an axis or a depth."),
        when: en("To show a hole, a keyway or a bore without a section view of the whole part."),
        steps: &[
            en("Click Broken-out Section and select the view."),
            en("Click the points of the outline around what is to be opened, and the first point again. It is made at once."),
        ],
        inputs: &[
            en("Region: drawn outline (Smooth: a curve through the points), circle, or half (a half section)."),
            en("Cut: through the axis of the hole or round body under the outline, or at a Depth from the front."),
            en("Cut open: the openings the view has; a click on one closes it."),
        ],
        creates: en("The view with the cut faces hatched and a thin break line around them, one undo step. It is made again when the part changes."),
        shortcuts: NONE,
        tips: en("With no hole or round body under the outline the cut is refused: choose At a depth. View Properties sets the hatching and the parts left whole."),
        dev: dev("commands::view_limit::RegionCommand::breakout", "View::shape (drawing_shape::Opening)"),
    },
    ToolHelp {
        id: "drw_dim_slope",
        summary: en("Dimensions how much a line rises, as a ratio, in percent or as an angle, with the slope symbol."),
        when: en("For wedges, ribs with draft and drainage falls."),
        steps: &[
            en("Click the sloping line."),
            en("If it is not measured against the horizontal, click the line it is measured against."),
            en("Click on empty paper where the text goes."),
        ],
        inputs: &[en("Written as: ratio 1:10, percent or angle; Text below, tolerance and format as every dimension.")],
        creates: en("A dimension stored in the view, one undo step. It follows the part."),
        shortcuts: NONE,
        tips: en("The symbol points the way the line falls."),
        dev: dev("commands::drawing_dims::DimensionTool (DimMode::Slope)", "drawing_dim::Dimension (DimKind::Slope)"),
    },
    ToolHelp {
        id: "drw_dim_taper",
        summary: en("Dimensions the taper of a cone: the change of its diameter over its length."),
        when: en("For tapered shaft ends and conical seats."),
        steps: &[
            en("Click a side of the cone: the other side is found. For a conical hole seen by its two lines, click both."),
            en("Click on empty paper where the text goes."),
        ],
        inputs: &[en("Written as: ratio 1:5, percent or the angle of the cone.")],
        creates: en("A dimension stored in the view, one undo step, with the taper symbol."),
        shortcuts: NONE,
        tips: en("A 1:5 taper loses 1 mm of diameter every 5 mm."),
        dev: dev("commands::drawing_dims::DimensionTool (DimMode::Taper)", "drawing_dim::Dimension (DimKind::Taper)"),
    },
    ToolHelp {
        id: "drw_dim_curve",
        summary: en("Dimensions the length of an arc or a curve along it."),
        when: en("For bent wires, slots and developed lengths."),
        steps: &[
            en("Click the arc, circle or curve."),
            en("Click on empty paper where the dimension goes."),
        ],
        inputs: &[en("The curve; text, tolerance and format as every dimension.")],
        creates: en("A dimension stored in the view, one undo step."),
        shortcuts: NONE,
        tips: en("The length is that of the curve as the view shows it: look square at the curve."),
        dev: dev("commands::drawing_dims::DimensionTool (DimMode::Curve)", "drawing_dim::Dimension (DimKind::Curve)"),
    },
    ToolHelp {
        id: "drw_sheet_template",
        summary: en("Takes the title block, or the whole frame, from a DXF file and fills its fields."),
        when: en("To draw on your company's sheet."),
        steps: &[
            en("Draw the title block in any program that writes DXF, with texts such as <PartNumber> where values go, 1 mm to 1 mm."),
            en("Click Title Block from File, choose the file and click OK. When the drawing has title blocks from files already, the window lists them; Open File... reads another."),
        ],
        inputs: &[
            en("Fields: <Title>, <DrawingNumber>, <PartNumber>, <Description>, <Nomenclature>, <Revision>, <PartRevision>, <Material>, <Mass>, <Scale>, <Sheet>, <Sheets>, <Format>, <Date>, <Created by>, <Approved by>, <Document>, and any parameter or property of the part by its name."),
            en("Title block: the built-in one, those the sheets have, or the file read."),
            en("Put it on: every sheet, this sheet, or the sheets after the first, for a small title block on those that follow."),
        ],
        creates: en("The drawing kept in the sheets, so the file is not needed afterwards; one undo step. New sheets get it too."),
        shortcuts: NONE,
        tips: en("A drawing about as large as the paper is taken as frame and title block together; a smaller one goes in the lower right corner. The mass is written when every body has a material."),
        dev: dev("commands::sheet_template::TemplateCommand", "DrawingSheet::template (drawing_template::SheetTemplate)"),
    },
    ToolHelp {
        id: "drw_table_file",
        summary: en("Puts a table read from a CSV or tab separated file on the sheet."),
        when: en("For tables of sizes, tolerances or notes kept in a spreadsheet."),
        steps: &[
            en("Click Table from File and choose the file."),
            en("Click where its upper left corner goes, or OK for the upper left corner of the sheet."),
        ],
        inputs: &[
            en("Header row: the first row is written as titles."),
            en("Follow the file: when the file changes, the drawing says so and Update takes its rows. Off, the table keeps what was read."),
        ],
        creates: en("A table on the sheet, one undo step; Table Properties changes it and ends the following."),
        shortcuts: NONE,
        tips: en("Commas, semicolons and tabs are told apart by themselves; quoted cells may hold them. A drawing that is opened does not look at the file: Update does, and from then on each return to the window, in a network Update only; when it is gone, or in a browser, the table keeps its rows."),
        dev: dev("commands::table_file::TableFile, params::table::read_cells", "drawing_annot::SheetTable"),
    },
];
