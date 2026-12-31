// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Drafting, the drawing document and its sheet and view
//! tools (docs/design/drafting.md).

use super::{en, Dev, Text, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-drafting/src/drawing.rs",
    "crates/kangal-core/src/drawing_session.rs",
    "crates/kangal-core/src/drawing_display.rs",
    "crates/kangal-core/src/workspace_drawing.rs",
    "crates/kangal-cmd-drafting/src/commands/drawing.rs",
    "crates/kangal-cmd-drafting/src/modules/drafting.rs",
];

const VIEW_FILES: &[&str] = &[
    "crates/kangal-drafting/src/drawing_view.rs",
    "crates/kangal-drafting/src/drawing_source.rs",
    "crates/kangal-cmd-drafting/src/commands/drawing_views/mod.rs",
    "crates/kangal-kernel/src/hlr.rs",
];

const NOTES: &[&str] = &["docs/design/drafting.md", "docs/format/kdraw.md"];

const SHEET_TESTS: &[&str] =
    &["crates/kangal-commands/tests/drafting/session_drawing_tests.rs::new_drawing_sheets_rename_delete_and_undo"];

const VIEW_TESTS: &[&str] = &[
    "crates/kangal-commands/tests/drafting/session_drawing_tests.rs::views_of_a_part_are_placed_beside_their_parent",
    "crates/kangal-commands/tests/drafting/session_drawing_tests.rs::a_changed_part_puts_the_drawing_out_of_date_until_update",
];

const fn sheet_dev(code: &'static str) -> Dev {
    Dev {
        code,
        files: FILES,
        events: "run, set_field, set_field_text, click, ok",
        data: "DocState::drawing (drawing::Drawing, DrawingSheet)",
        kernel: "",
        tests: SHEET_TESTS,
        notes: NOTES,
    }
}

const fn view_dev(code: &'static str) -> Dev {
    Dev {
        code,
        files: VIEW_FILES,
        events: "run, click, set_field, drawing_point, ok",
        data: "drawing::View (ViewKind, Frame, ViewCache), Cx::drawing (drawing_source::Sources)",
        kernel: "hlr::project, hlr::section, draw2d::Prim::clipped",
        tests: VIEW_TESTS,
        notes: NOTES,
    }
}

const DIM_FILES: &[&str] = &[
    "crates/kangal-drafting/src/drawing_dim.rs",
    "crates/kangal-drafting/src/drawing_true.rs",
    "crates/kangal-cmd-drafting/src/commands/drawing_dims.rs",
    "crates/kangal-drafting/src/drafting_symbols/dimension.rs",
    "crates/kangal-drafting/src/drafting_symbols/gdt.rs",
    "crates/kangal-cmd-drafting/src/commands/dim_rows.rs",
    "crates/kangal-cmd-drafting/src/commands/frame_rows.rs",
    "crates/kangal-drafting/src/drawing_dim_look.rs",
];

const DIM_TESTS: &[&str] = &[
    "crates/kangal-commands/tests/drafting/session_drawing_tests.rs::dimensions_follow_the_part_and_report_lost_edges",
    "crates/kangal-commands/tests/drafting/session_drawing_tests.rs::dimension_properties_tolerances_and_gdt",
    "crates/kangal-commands/tests/drafting/session_drawing_slanted_tests.rs::a_length_in_an_isometric_view_is_refused",
];

const ANNOT_FILES: &[&str] = &[
    "crates/kangal-drafting/src/drawing_annot.rs",
    "crates/kangal-cmd-drafting/src/commands/drawing_annots.rs",
    "crates/kangal-cmd-drafting/src/commands/drawing_marks.rs",
    "crates/kangal-drafting/src/drafting_symbols/annotation.rs",
    "crates/kangal-drafting/src/drafting_symbols/roughness.rs",
    "crates/kangal-drafting/src/drafting_symbols/table.rs",
];

const ANNOT_TESTS: &[&str] = &[
    "crates/kangal-commands/tests/drafting/session_drawing_tests.rs::annotations_geometry_and_tables_on_a_part_drawing",
    "crates/kangal-commands/tests/drafting/session_drawing_tests.rs::bill_of_material_and_generated_balloons_of_a_product",
];

const EDIT_FILES: &[&str] = &[
    "crates/kangal-cmd-drafting/src/commands/drawing_edit.rs",
    "crates/kangal-cmd-drafting/src/drawing_region.rs",
    "crates/kangal-drafting/src/drawing_annot.rs",
    "crates/kangal-core/src/drawing_display.rs",
];

const EDIT_TESTS: &[&str] = &[
    "crates/kangal-commands/tests/drafting/session_drawing_gen_tests.rs::placed_items_are_edited_filled_by_area_and_renumbered",
    "crates/kangal-cmd-drafting/src/drawing_region.rs::a_plate_with_a_hole_and_a_rib_fills_the_side_clicked",
];

const fn edit_dev(code: &'static str) -> Dev {
    Dev {
        code,
        files: EDIT_FILES,
        events: "run, click, drawing_point, drawing_edit (a double-click on the sheet), set_field, set_field_text, ok",
        data: "drawing_annot::Annotation::kind, drawing_dim::GdtNote::kind; AnnotKind::AreaFill::holes",
        kernel: "none",
        tests: EDIT_TESTS,
        notes: NOTES,
    }
}

const fn annot_dev(code: &'static str) -> Dev {
    Dev {
        code,
        files: ANNOT_FILES,
        events: "run, drawing_point, click, set_field, set_field_text, ok; drawing_move_view drags",
        data: "drawing::View::annotations, DrawingSheet::annotations and tables (drawing_annot::Annotation, SheetTable), drawing_source::Resolved::bom",
        kernel: "hlr::ProjectedEdge::source",
        tests: ANNOT_TESTS,
        notes: NOTES,
    }
}

const fn dim_dev(code: &'static str) -> Dev {
    Dev {
        code,
        files: DIM_FILES,
        events: "run, drawing_point, set_field, set_field_text, ok; drawing_move_view drags",
        data: "drawing::View::dimensions (drawing_dim::Dimension, GeomRef), View::gdt (GdtNote)",
        kernel: "hlr::ProjectedEdge::source",
        tests: DIM_TESTS,
        notes: NOTES,
    }
}

const GEN_FILES: &[&str] = &[
    "crates/kangal-model/src/drawing_generate/mod.rs",
    "crates/kangal-drafting/src/drawing_generate/run.rs",
    "crates/kangal-drafting/src/drawing_generate/datum.rs",
    "crates/kangal-drafting/src/drawing_generate/steps.rs",
    "crates/kangal-cmd-drafting/src/commands/drawing_generate.rs",
    "crates/kangal-drafting/src/drawing_dim.rs",
];

const GEN_TESTS: &[&str] = &[
    "crates/kangal-commands/tests/drafting/session_drawing_gen_shaft_tests.rs::a_shaft_off_its_zero_gets_every_step_and_length",
    "crates/kangal-commands/tests/drafting/session_drawing_gen_tests.rs::generate_dimensions_puts_the_part_dimensions_on_the_views_once",
    "crates/kangal-commands/tests/drafting/session_drawing_gen_tests.rs::generate_dimensions_step_by_step_keeps_skips_and_cancels",
];

const fn gen_dev(code: &'static str) -> Dev {
    Dev {
        code,
        files: GEN_FILES,
        events: "run, click (views), set_field, press, ok, cancel",
        data: "drawing_source::Resolved::design (drawing_generate::DesignDim), drawing_dim::Dimension::generated",
        kernel: "hlr::ViewFrame::to_plane",
        tests: GEN_TESTS,
        notes: NOTES,
    }
}

/// Rows several commands share (docs/design/product-drawing-options.md).
const SHEET_MORE: Text = en("Paper may be another size than the formats: type its width and height. More: Frame and Title block, each shown or not, and what the title block says: Title, Drawing number, Created by, Approved by, Revision.");
const TURN_ROW: Text = en("Turned by: turns what the view shows on the paper, counter-clockwise.");
const VIEW_ROWS: Text = en("Hidden lines, and under More: Axis lines, Centre marks, Threads, Tangent edges (shown, thin or not shown), No name and scale below, Not in line with its parent. The next view of the same command starts with them.");
const SECTION_ROWS: Text = en("A section view has also: Cut faces only (nothing behind them), and under More: Depth behind the plane, Hatch angle, Hatch spacing, Another hatch for each part, and the list of the product's parts, where a click leaves a part whole (bolts, shafts).");
const STEPS_ROW: Text = en("Cut in steps: after the two ends of the first cut, each further click is the end of another cut parallel to it, that starts where the last one ends; OK makes the view.");
const BENDS_ROW: Text = en("Cut with bends: the further cuts run in any direction, and each is shown turned into the plane of the first, at its true length. OK makes the view. A click beside a hole's centre goes on it, and the cut follows the hole when the part changes.");
const FIT_ROW: Text = en("Fit the sheet: the largest standard scale that leaves room for the views from the left and from above. The first view takes it by itself when it is too large for the sheet's scale.");
const WITH_ROW: Text = en("Other views: makes the views from the left and from above, or all five, with an isometric one if wanted, at one scale, lined up with each other and in the middle of the sheet.");
const ROOM_ROW: Text = en("No room on the sheet (after OK, when the views do not go on it): what they need, what the frame has, and buttons for the scale that fits, the next larger sheet that does, or to place them all the same.");
const NAMED_ROW: Text = en("Look as a named view: the views kept in the part or product (Named Views); the drawing looks from there. Their sections and perspective are not taken over.");
const DETAIL_ROW: Text =
    en("Region: a circle (Radius), a rectangle (Width, Height) about the middle clicked, or a Drawn outline: click its points, then the first one again.");
const DIM_ROWS: Text = en("Tolerance (none, plus-minus, deviations, limits, ISO 286 class or fit: typed, or chosen by what it is for, with the sizes or the play it gives), and under More: Prefix, Value, Suffix, Text below, Half dimension (one arrow, the line past the middle), Arrows and the side they are on, Decimals, Trailing zeros, Inches too, Written as (theoretically exact, reference), the form of a chamfer, the distance of stacked lines. Decimals, inches and arrows stay for the next dimension.");
const DIM_MORE: Text = en("More: Decimals, Trailing zeros, Inches too (in brackets) with their decimals, Written as (plain, theoretically exact in a box, reference in parentheses), Arrows inside or outside, the form of a chamfer, the distance of stacked lines. Click more dimensions to change them together: only the rows you change are written on them. A circle can be written by its diameter or its radius (Circle by, in Dimension Properties).");
const GDT_MORE: Text = en("A tolerance frame has under More: All around (a circle on the leader), and a Second line with its own characteristic, tolerance, zone and datums.");
const HEIGHT_ROW: Text = en("Letter height of a text: paper mm, 0 for the drawing's own.");
const BOM_LOOK: Text = en("Columns, in their order: Number, Part Number, Quantity, Type, Description, Nomenclature, Revision, Material, Mass, Total Mass or the name of a property of the parts; Name = Title gives another heading, a number after a colon the width in mm. Rows of all levels; Order (as in the product, by number, by part number); Rows in one piece: a longer list goes on beside itself; Header on top: the rows go down from it.");
const CELLS_ROW: Text = en("A typed table has its Contents, a line per row and | between cells, and First row is a header.");

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "new_drawing",
        summary: en("Makes a new drawing with one sheet and opens it in Drafting."),
        when: en("To make the 2D drawings of a part or a product: views projected from the 3D, on ISO paper with a frame and a title block."),
        steps: &[
            en("File > New Drawing, or Drafting in START. The drawing (Drawing1, Drawing2, ...) becomes the active document and its New Drawing dialog opens."),
            en("Choose the standard, the paper format (A0 to A4) and the orientation, then OK. Sheet.1 is laid out with its frame and title block."),
            en("Open the part or product to draw (it may be open already) and add a Front View."),
        ],
        inputs: &[en("Standard: ISO. Format: A0 to A4 (A0 by default). Orientation: landscape or portrait. Projection method: first angle (ISO) or third angle. Scale: 1:1 by default.")],
        creates: en("A drawing document (.kdraw when saved)."),
        shortcuts: NONE,
        tips: en("The drawing points to the parts and products it shows by their identity; saving it writes where they are, relative to the drawing. A drawing opened without its 3D shows what its views last projected."),
        dev: sheet_dev("Workspace::run(\"new_drawing\") -> Workspace::new_drawing (Document::new_drawing), then drw_new_drawing (commands::drawing::SheetSetup)"),
    },
    ToolHelp {
        id: "drw_new_drawing",
        summary: en("The New Drawing dialog: the standard, paper format and orientation of the new drawing."),
        when: en("Opened by New Drawing on the drawing it made."),
        steps: &[en("Choose the values and click OK; Cancel keeps A0 landscape ISO.")],
        inputs: &[en("Standard, Format, Orientation, Projection method, Scale."), SHEET_MORE],
        creates: en("Nothing of its own: the settings of Sheet.1, not an undo step."),
        shortcuts: NONE,
        tips: en("Sheet Setup changes them later."),
        dev: sheet_dev("commands::drawing::SheetSetup::new_drawing"),
    },
    ToolHelp {
        id: "drw_sheet_setup",
        summary: en("Changes the paper format, orientation, projection method and scale of the active sheet."),
        when: en("When the views do not fit the sheet, or another format is wanted."),
        steps: &[en("Click Sheet Setup; the dialog shows the active sheet's settings. Change them and click OK.")],
        inputs: &[en("Format A0 to A4, Orientation, Projection method, Scale (1:2, 2:1 or a number)."), SHEET_MORE],
        creates: en("The sheet's new settings, one undo step. The frame and the title block follow."),
        shortcuts: NONE,
        tips: en("The views keep their places and scales; the sheet's scale is the one new views get and the title block shows."),
        dev: sheet_dev("commands::drawing::SheetSetup::sheet_setup"),
    },
    ToolHelp {
        id: "drw_new_sheet",
        summary: en("Adds a sheet like the active one and makes it active."),
        when: en("When the views need more room, or for another part of the set."),
        steps: &[en("Click New Sheet: Sheet.2 (the next number) is added below the others in the tree and shown.")],
        inputs: &[],
        creates: en("A sheet, one undo step."),
        shortcuts: NONE,
        tips: en("The new sheet takes the paper, orientation, scale and projection method of the active one."),
        dev: sheet_dev("commands::drawing::NewSheet -> Drawing::add_sheet"),
    },
    ToolHelp {
        id: "drw_rename_sheet",
        summary: en("Renames a sheet."),
        when: en("To give the sheets meaningful names."),
        steps: &[en("Click Rename Sheet: the box holds the active sheet; click another in the tree to change it. Type the name and click OK.")],
        inputs: &[en("Sheet (selection box), Name.")],
        creates: en("The new name, one undo step."),
        shortcuts: NONE,
        tips: en("Two sheets cannot have the same name."),
        dev: sheet_dev("commands::drawing::SheetCommand::rename"),
    },
    ToolHelp {
        id: "drw_delete_sheet",
        summary: en("Deletes a sheet and its views."),
        when: en("When a sheet is no longer needed."),
        steps: &[en("Click Delete Sheet: the box holds the active sheet; click another in the tree to change it, then OK. Delete with a sheet selected in the tree does the same.")],
        inputs: &[en("Sheet (selection box).")],
        creates: en("The sheet is removed with its views and the views made from them, one undo step."),
        shortcuts: NONE,
        tips: en("The last sheet of a drawing cannot be deleted."),
        dev: sheet_dev("commands::drawing::SheetCommand::delete -> Drawing::remove_sheet"),
    },
    ToolHelp {
        id: "drw_activate_sheet",
        summary: en("Makes a sheet the active one: the one shown and the one new views go on."),
        when: en("To work on another sheet."),
        steps: &[en("Click Activate Sheet, then the sheet in the tree.")],
        inputs: &[en("Sheet (selection box).")],
        creates: en("Nothing: which sheet is shown is not an undo step."),
        shortcuts: NONE,
        tips: en("The active sheet is underlined in the tree."),
        dev: sheet_dev("commands::drawing::SheetCommand::activate"),
    },
    ToolHelp {
        id: "drw_front_view",
        summary: en("Makes the first view of a part or product, on a plane or planar face of it."),
        when: en("To start a drawing: the other views are made from this one."),
        steps: &[
            en("Click Front View. The dialog lists the open parts and products; the one made active last is chosen."),
            en("Make the part's window active and click a plane or a planar face: the drawing comes back with it in the Plane box. Or choose the XY, YZ or ZX plane of the chosen document in the dialog."),
            en("Click OK: the view is projected and put left of the sheet's middle, at the sheet's scale."),
        ],
        inputs: &[en("Document (list), Plane (selection box), Plane of the document (XY, YZ, ZX; ZX, the model's front, by default), Scale."), NAMED_ROW, FIT_ROW, WITH_ROW, ROOM_ROW, TURN_ROW, VIEW_ROWS],
        creates: en("A view, Front view, and the other views asked for; one undo step."),
        shortcuts: NONE,
        tips: en("A face is looked at from outside the material. With a product, every instance is drawn in its place."),
        dev: view_dev("commands::drawing_views::ViewCommand (Which::Front), drawing_view::front_frame"),
    },
    ToolHelp {
        id: "drw_projection_view",
        summary: en("Projects a view from another, lined up with it."),
        when: en("For the left, right, top, bottom and rear views of a front view."),
        steps: &[en("Click Projection View, select the parent view, choose the side it is seen from and click OK.")],
        inputs: &[en("Parent view (selection box), Seen from (left, right, top, bottom, rear), Scale (the parent's by default)."), ROOM_ROW, VIEW_ROWS],
        creates: en("A view (Left view, Top view, ...) placed as first-angle projection puts it: the view from the left on the right of its parent, the view from above below it. Third angle puts it on the other side."),
        shortcuts: NONE,
        tips: en("Dragging the view keeps it lined up with its parent; dragging the parent takes it along. Without room in its line, the views lined up with each other move together to make some."),
        dev: view_dev("ViewCommand (Which::Projection), drawing_view::projection_frame, projection_side, beside"),
    },
    ToolHelp {
        id: "drw_isometric_view",
        summary: en("Makes a picture of the part from one of its eight corners, whole or with a quarter cut away."),
        when: en("To show the part in 3D on the sheet."),
        steps: &[en("Click Isometric View; select a parent view, or leave the box empty and choose the document. Click OK.")],
        inputs: &[en("Parent view (optional), Document, From (the corner it looks from), Axes (all alike, or the depth at half), Scale."), en("Cut away: a quarter or half towards the eye, down to a point typed in the space of the document; the middle to begin with."), TURN_ROW, VIEW_ROWS],
        creates: en("A view, Isometric view, one undo step."),
        shortcuts: NONE,
        tips: en("Without a parent it starts from the model's front (X to the right, Z up). Give lengths and angles in the other views: on paper they are not true here, and the dimension tools refuse them."),
        dev: view_dev("ViewCommand (Which::Isometric), drawing_view::isometric_frame"),
    },
    ToolHelp {
        id: "drw_auxiliary_view",
        summary: en("Looks at a view perpendicular to a line in it."),
        when: en("To show the true shape of an inclined face."),
        steps: &[
            en("Click Auxiliary View and select the parent view."),
            en("Click the inclined edge, then the side of the part the view goes to: it is made. Or type the angle of the line and click OK."),
        ],
        inputs: &[en("Parent view, Line angle (from the view's horizontal), Reverse direction, Scale."), VIEW_ROWS],
        creates: en("A view, Auxiliary view A, folded out of its parent about the line, and an arrow with its letter in the parent."),
        shortcuts: NONE,
        tips: en("A view square to an edge turns with it when the part changes."),
        dev: view_dev("ViewCommand (Which::Auxiliary), drawing_view::auxiliary_frame"),
    },
    ToolHelp {
        id: "drw_section_view",
        summary: en("Cuts the part along a line in a view and shows the cut, hatched."),
        when: en("To show the inside of a part."),
        steps: &[
            en("Click Section View and select the parent view."),
            en("Click the two ends of the cut line in the view: the section is made at the second click. Or type the ends in the dialog and click OK."),
        ],
        inputs: &[en("Parent view, Start and End of the cut line (the view's mm), Reverse direction, Scale."), VIEW_ROWS, SECTION_ROWS, STEPS_ROW, BENDS_ROW],
        creates: en("A view, Section view A-A, with its cut faces hatched at 45 degrees, and the cut line with its arrows and letters in the parent."),
        shortcuts: NONE,
        tips: en("The arrows show the side looked at; Reverse direction looks the other way."),
        dev: view_dev("ViewCommand (Which::Section), drawing_view::section_frame, hlr::section"),
    },
    ToolHelp {
        id: "drw_detail_view",
        summary: en("Shows the part of a view inside a circle, enlarged."),
        when: en("For small features a view's scale does not show."),
        steps: &[
            en("Click Detail View and select the parent view."),
            en("Click the circle's centre, then a point of the circle: the detail is made. Or type them and click OK."),
        ],
        inputs: &[en("Parent view, Centre X and Y, Radius (the view's mm), Scale (twice the parent's by default)."), VIEW_ROWS, DETAIL_ROW],
        creates: en("A view, Detail A, clipped by its circle, and the circle with its letter in the parent."),
        shortcuts: NONE,
        tips: en("The detail keeps its parent's direction."),
        dev: view_dev("ViewCommand (Which::Detail), draw2d::ClipRegion::Circle"),
    },
    ToolHelp {
        id: "drw_view_properties",
        summary: en("Changes a view's name, scale, letter, cut line and what it shows: hidden lines, axis lines, centre marks, threads, the parts of a product."),
        when: en("To enlarge a view, to show its hidden edges, or to draw the axes of its holes and shafts."),
        steps: &[en("Click View Properties, select a view, change its rows and click OK. A double-click on a view in the tree opens it too.")],
        inputs: &[en("View, Name, Scale, Hidden lines, Axis lines, Centre marks, Threads (all off on a new view)."), en("Letter, Cut line and Look other way of a section; centre and radius of a round detail. The cut line is typed as points in mm of the view it is in: `-50, 0; 50, 0`."), en("Of a product: Components as in one of its named views that keeps places, a second one drawn thin besides, and how each part is drawn: a click goes from drawn to left out, thin and as a neighbour."), VIEW_ROWS, SECTION_ROWS],
        creates: en("The view's new properties, one undo step; hidden lines and dress-up project it again."),
        shortcuts: NONE,
        tips: en("Axis lines go along cylinders and cones seen side-on, centre marks across circles seen face-on, 3 mm past the outline on paper. Threads are the thin lines of Thread/Tap features (ISO 6410)."),
        dev: view_dev("commands::drawing::ViewProperties, drawing_view::project (hlr::axes, hlr::threads)"),
    },
    ToolHelp {
        id: "drw_insert_dxf",
        summary: en("Inserts a DXF drawing into the active sheet as a 2D block."),
        when: en("For a frame and title block drawn elsewhere, a logo, or a 2D profile."),
        steps: &[
            en("Click Insert DXF and choose the file."),
            en("Click on the sheet where the lower left corner of the drawing goes, or click OK to centre it on the sheet."),
        ],
        inputs: &[en("The DXF file (ASCII: lines, arcs, circles, polylines, text, blocks), Scale (1:1 by default).")],
        creates: en("A 2D block, kept in the drawing: the file is not needed again. One undo step; drag it to move it, Delete removes it."),
        shortcuts: NONE,
        tips: en("The units come from the file's header; entities that are not read are skipped."),
        dev: Dev {
            code: "commands::drawing_insert::InsertDxf -> FileRequest::Import -> Session::import_file -> drawing_import (export::dxf_import::read) -> drawing_block::Block",
            files: &[
                "crates/kangal-cmd-drafting/src/commands/drawing_insert.rs",
                "crates/kangal-drafting/src/drawing_block.rs",
                "crates/kangal-exchange/src/export/dxf_import.rs",
            ],
            events: "run; the front end answers FileRequest::Import with the file's bytes (import_file); drawing_point or ok",
            data: "DrawingSheet::blocks (drawing_block::Block)",
            kernel: "",
            tests: &["crates/kangal-commands/tests/drafting/session_drawing_tests.rs::insert_dxf_places_a_block_that_moves_and_deletes"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "drw_dimension",
        summary: en("Dimensions what you click: a line's length, a circle's diameter, an arc's radius, the distance or the angle between two edges."),
        when: en("For most dimensions of a view: the general tool."),
        steps: &[
            en("Click an edge of a view (within 1.5 mm), or a vertex (within 1 mm: a line's end, an arc's end, a centre) to measure from that point."),
            en("Optionally click a second edge or vertex of the same view: two parallel lines give their distance (the two outlines of one cylinder seen side-on its diameter, with Ø), two other lines their angle, a line and a circle the distance from the centre to the line, two vertices the distance between them."),
            en("Move the cursor: the dimension follows it, in orange. Click on empty paper where the dimension line goes, or click OK to put it 10 mm off what it measures."),
        ],
        inputs: &[en("Edges of one view (lines, circles, arcs; the outlines of curved faces; circles seen edge-on are lines). Orientation: Automatic (from where the line is put), Horizontal, Vertical or Aligned. On a round: a click counts for the round itself, for the side of it you click, or for the corner it rounds off."), DIM_ROWS],
        creates: en("A dimension stored in the view, one undo step. Dragging a length moves its line across what it measures and slides its text along the line; other dimensions move whole. Delete removes it, Dimension Properties changes its text, tolerance and arrows."),
        shortcuts: NONE,
        tips: en("It refers to the model edges, not to 2D points: after Update it follows the part. When an edge is gone it stays where it was and the view's tree row reports it. In an isometric view, or another that looks at the part aslant, lengths and angles are not true: they are refused there, unless you type the value. A diameter is taken from the two sides of a cylinder."),
        dev: dim_dev("commands::drawing_dims::DimensionTool (DimMode::Auto)"),
    },
    ToolHelp {
        id: "drw_dim_chained",
        summary: en("Chains dimensions between neighbouring points on one line."),
        when: en("For a row of holes or steps measured one after the other."),
        steps: &[
            en("Click the edges in order: a line counts with its end nearer the click, a circle with its centre."),
            en("Click on empty paper where the dimension line goes, or click OK to put it 10 mm off what it measures."),
        ],
        inputs: &[en("Two or more edges of one view. Orientation as in Dimensions."), DIM_ROWS],
        creates: en("A dimension stored in the view, one undo step. Drag it to move it, Delete removes it, Dimension Properties changes its text, tolerance and arrows."),
        shortcuts: NONE,
        tips: en("ISO 129-1 chain dimensioning; tolerances add up along a chain."),
        dev: dim_dev("commands::drawing_dims::DimensionTool (DimMode::Chained)"),
    },
    ToolHelp {
        id: "drw_dim_cumulated",
        summary: en("Dimensions every point from the first on one line, with running values."),
        when: en("For positions from one datum edge, in little space."),
        steps: &[
            en("Click the origin edge first, then the others."),
            en("Click on empty paper where the dimension line goes, or click OK to put it 10 mm off what it measures."),
        ],
        inputs: &[en("Two or more edges of one view. Orientation as in Dimensions."), DIM_ROWS],
        creates: en("A dimension stored in the view, one undo step. Drag it to move it, Delete removes it, Dimension Properties changes its text, tolerance and arrows."),
        shortcuts: NONE,
        tips: en("The origin carries a small circle and 0."),
        dev: dim_dev("commands::drawing_dims::DimensionTool (DimMode::Cumulated)"),
    },
    ToolHelp {
        id: "drw_dim_stacked",
        summary: en("Dimensions every point from the first, each on its own line."),
        when: en("For parallel dimensioning from a datum edge."),
        steps: &[
            en("Click the origin edge first, then the others."),
            en("Click where the first dimension line goes; the next ones follow 7 mm apart."),
        ],
        inputs: &[en("Two or more edges of one view. Orientation as in Dimensions."), DIM_ROWS],
        creates: en("A dimension stored in the view, one undo step. Drag it to move it, Delete removes it, Dimension Properties changes its text, tolerance and arrows."),
        shortcuts: NONE,
        tips: en("Parallel dimensions avoid the build-up of a chain."),
        dev: dim_dev("commands::drawing_dims::DimensionTool (DimMode::Stacked)"),
    },
    ToolHelp {
        id: "drw_dim_angle",
        summary: en("Dimensions the angle between two lines."),
        when: en("For a taper, a chamfer angle or an inclined face."),
        steps: &[
            en("Click two lines of one view that are not parallel."),
            en("Click inside the angle to dimension: any of the four angles the lines make."),
        ],
        inputs: &[en("Two lines of one view."), DIM_ROWS],
        creates: en("A dimension stored in the view, one undo step. Drag it to move it, Delete removes it, Dimension Properties changes its text, tolerance and arrows."),
        shortcuts: NONE,
        tips: en("The value is in degrees."),
        dev: dim_dev("commands::drawing_dims::DimensionTool (DimMode::Angle)"),
    },
    ToolHelp {
        id: "drw_dim_radius",
        summary: en("Dimensions the radius of a circle or arc."),
        when: en("For fillets and rounded ends."),
        steps: &[
            en("Click a circle or arc of a view."),
            en("Click on empty paper where the dimension line goes, or click OK to put it 10 mm off what it measures."),
        ],
        inputs: &[en("A circle or arc."), DIM_ROWS],
        creates: en("A dimension stored in the view, one undo step. Drag it to move it, Delete removes it, Dimension Properties changes its text, tolerance and arrows."),
        shortcuts: NONE,
        tips: en("The value is written with R."),
        dev: dim_dev("commands::drawing_dims::DimensionTool (DimMode::Radius)"),
    },
    ToolHelp {
        id: "drw_dim_diameter",
        summary: en("Dimensions the diameter of a circle or arc, or of a cylinder seen side-on."),
        when: en("For holes and shafts seen end-on, and turned parts seen from the side."),
        steps: &[
            en("Click a circle or arc of a view, or one outline of a cylinder seen side-on (its other outline comes with it)."),
            en("Click on empty paper where the dimension line goes, or click OK to put it 10 mm off what it measures."),
        ],
        inputs: &[en("A circle or arc, or an outline of a cylinder."), DIM_ROWS],
        creates: en("A dimension stored in the view, one undo step. Drag it to move it, Delete removes it, Dimension Properties changes its text, tolerance and arrows."),
        shortcuts: NONE,
        tips: en("The value is written with Ø; Dimensions makes this from a full circle, or from both outlines of a cylinder, too. On outlines it follows the cylinder's face through an update."),
        dev: dim_dev("commands::drawing_dims::DimensionTool (DimMode::Diameter)"),
    },
    ToolHelp {
        id: "drw_dim_chamfer",
        summary: en("Dimensions a chamfer as length x angle."),
        when: en("For chamfers seen side-on."),
        steps: &[
            en("Click the chamfer's edge."),
            en("Optionally click the edge the length is measured along (by default the view's horizontal)."),
            en("Click on empty paper where the dimension line goes, or click OK to put it 10 mm off what it measures."),
        ],
        inputs: &[en("The chamfer line, and a reference line."), DIM_ROWS],
        creates: en("A dimension stored in the view, one undo step. Drag it to move it, Delete removes it, Dimension Properties changes its text, tolerance and arrows."),
        shortcuts: NONE,
        tips: en("Written as 2 x 45°."),
        dev: dim_dev("commands::drawing_dims::DimensionTool (DimMode::Chamfer)"),
    },
    ToolHelp {
        id: "drw_dim_properties",
        summary: en("Changes a dimension's text, tolerance and arrows."),
        when: en("To add a tolerance or a fit, a prefix such as 2x, or to write a value of your own."),
        steps: &[
            en("Click Dimension Properties, then click a dimension on the sheet (or select it first)."),
            en("Change the rows and click OK."),
        ],
        inputs: &[en("Prefix, Value (empty: the measured value), Suffix, Tolerance: none, plus-minus, deviations, limits or ISO 286 class or fit (H7, H7/g6, with the deviations if asked), Arrows: open, filled, closed, oblique, dot or none."), en("Text above; Count others like it writes 4x before the size of a round and counts again on Update. For a length: slanted extension lines, one or both of them left out, the text beside on a leader. For a radius: from the centre, only the arrow, or with a kink when the centre is far away."), DIM_MORE],
        creates: en("The dimension's new text, one undo step."),
        shortcuts: NONE,
        tips: en("An ISO 286 class is checked against the standard's tables; the deviations are looked up for the measured size."),
        dev: dim_dev("commands::dim_rows::DimProperties"),
    },
    ToolHelp {
        id: "drw_gdt",
        summary: en("Adds a geometrical tolerance frame (ISO 1101) pointing at an edge or a dimension."),
        when: en("To tolerance the form, orientation, location or run-out of a feature."),
        steps: &[
            en("Click the edge, or the dimension of the feature of size, it applies to."),
            en("Choose the characteristic, the value and the datums."),
            en("Click where the frame goes, or OK."),
        ],
        inputs: &[en("Characteristic (14 ISO 1101 symbols, Position by default), Tolerance, Cylindrical zone (Ø), Modifier of the tolerance (none, maximum material: M in a circle, least material: L in a circle), Datums (up to three letters: A B C; a datum written A(M) or A(L) gets its modifier)."), GDT_MORE],
        creates: en("A frame with its leader, stored in the view, one undo step."),
        shortcuts: NONE,
        tips: en("A frame on a dimension follows the dimension; on an edge it follows the edge after Update."),
        dev: dim_dev("commands::drawing_dims::GdtTool::frame"),
    },
    ToolHelp {
        id: "drw_dim_thread",
        summary: en("Dimensions a cosmetic thread with its designation: M8, or M8x1 for a fine pitch."),
        when: en("On a view that draws threads (View Properties: Threads), for a tapped hole or a threaded shaft."),
        steps: &[en("Click the thin line of the thread: in a side view the dimension goes across its two lines, in an end view on its three-quarter circle.")],
        inputs: &[en("A thread line of a view.")],
        creates: en("A dimension written with the thread's designation, one undo step; it follows the thread after Update."),
        shortcuts: NONE,
        tips: en("The value is the thread's nominal size from the part (Thread/Tap), not the measured line: on a shaft the thin line is the minor diameter."),
        dev: dim_dev("commands::drawing_dims::ThreadDimTool; drawing::THREAD_SOURCE numbers the thread lines"),
    },
    ToolHelp {
        id: "drw_datum_feature",
        summary: en("Adds a datum feature indicator: a triangle on an edge or a dimension, and its letter in a square."),
        when: en("To name the datums that tolerance frames refer to."),
        steps: &[
            en("Click the edge or dimension."),
            en("Click where the letter goes, or OK."),
        ],
        inputs: &[en("Letter: the next one not used in the drawing (A, B, ...).")],
        creates: en("A datum feature stored in the view, one undo step."),
        shortcuts: NONE,
        tips: en("Deleting a dimension deletes the frames and datums on it."),
        dev: dim_dev("commands::drawing_dims::GdtTool::datum"),
    },
    ToolHelp {
        id: "drw_text",
        summary: en("Writes a text on the sheet or in a view, with a leader when an edge is clicked first."),
        when: en("For notes, part markings and any free text."),
        steps: &[
            en("Type the text in the dialog; Enter starts a new line."),
            en("To point at something, click its edge first."),
            en("Click where the text goes (with a leader: where its shoulder goes), or OK."),
        ],
        inputs: &[en("Text; an edge for the leader."), HEIGHT_ROW],
        creates: en("A text in the view whose frame holds the click (it moves with the view), else on the sheet; one undo step. Its leader follows its edge after Update."),
        shortcuts: NONE,
        tips: en("Frame puts a box, a rounded box, a circle or a flag round it. Write <Pad.1\\FirstLimit>, <PartNumber> or a parameter's name between < > to show its value from the view's 3D; Update takes the value again."),
        dev: annot_dev("commands::drawing_annots::NoteTool::text"),
    },
    ToolHelp {
        id: "drw_note_properties",
        summary: en("Changes what a placed annotation says: a text, a balloon's number, a roughness symbol, a tolerance frame or datum, the hatching of an area fill."),
        when: en("To correct or complete a note after it was placed, without placing it again."),
        steps: &[
            en("Click the annotation on the sheet, select it first, or double-click it (with no command running)."),
            en("Change its rows in the dialog and click OK."),
        ],
        inputs: &[en("An annotation of a view or the sheet, or a tolerance frame or datum feature."), GDT_MORE, HEIGHT_ROW],
        creates: en("The same annotation with its new contents, where it was; one undo step (none when nothing changed)."),
        shortcuts: NONE,
        tips: en("A double-click on a dimension opens Dimension Properties, on a view View Properties. Lines, circles, arcs and centre lines have nothing to edit: drag them."),
        dev: edit_dev("commands::drawing_edit::NoteProperties"),
    },
    ToolHelp {
        id: "drw_renumber_balloons",
        summary: en("Numbers the balloons of the sheet, or of the picked views, again from 1."),
        when: en("After balloons were added, moved or deleted, so their numbers read in order round the drawing."),
        steps: &[
            en("Optionally pick the views (none: every view of the sheet)."),
            en("Choose the order and click OK."),
        ],
        inputs: &[en("Views; Order: clockwise round each view from twelve o'clock, by rows left to right, or to the bill of material row of the component each balloon points at.")],
        creates: en("The balloons' new numbers, views taken top to bottom and left to right; one undo step."),
        shortcuts: NONE,
        tips: en("Bill of material rows keeps the number of a balloon that points at no component; the other orders number every balloon."),
        dev: edit_dev("commands::drawing_edit::RenumberBalloons"),
    },
    ToolHelp {
        id: "drw_balloon",
        summary: en("Adds a balloon (ISO 6433) pointing at an edge."),
        when: en("To number the parts of an assembly view."),
        steps: &[
            en("Click the edge of the part."),
            en("Click where the balloon goes, or OK."),
        ],
        inputs: &[en("Number: on a product view that of the part in the bill of material; it then follows the product until it is typed over. Else one more than the highest balloon.")],
        creates: en("A balloon stored in the view, one undo step; it follows its edge after Update."),
        shortcuts: NONE,
        tips: en("Generate Balloons puts one on every component at once."),
        dev: annot_dev("commands::drawing_annots::NoteTool::balloon"),
    },
    ToolHelp {
        id: "drw_roughness",
        summary: en("Adds a surface texture symbol (ISO 1302) standing on an edge."),
        when: en("To give the roughness a surface needs."),
        steps: &[
            en("Click the edge of the surface."),
            en("Set the process and the requirement (Ra 3.2)."),
            en("Click on the side the symbol stands on, or OK."),
        ],
        inputs: &[en("Process: any, material removed (the default) or not removed; Requirement; Method; All around; On a leader: the symbol stands upright where clicked, a leader runs to the surface.")],
        creates: en("A symbol stored in the view, square to its edge; one undo step."),
        shortcuts: NONE,
        tips: en("It follows the edge after Update; drag it to the other side to turn it over."),
        dev: annot_dev("commands::drawing_annots::RoughnessTool"),
    },
    ToolHelp {
        id: "drw_axis_line",
        summary: en("Draws the axis line between the two sides of a cylinder seen side-on."),
        when: en("For a hole or shaft whose axis View Properties did not draw, or one alone."),
        steps: &[en("Click the two lines of the cylinder in a view.")],
        inputs: &[en("Two lines of one view.")],
        creates: en("A chain line halfway between them, run past their ends; one undo step. It follows the lines after Update."),
        shortcuts: NONE,
        tips: en("Generate Axis in View Properties draws all of them at once."),
        dev: annot_dev("commands::drawing_annots::AxisTool::axis"),
    },
    ToolHelp {
        id: "drw_center_line",
        summary: en("Draws the centre lines of a circle or arc."),
        when: en("For one hole whose centre mark View Properties did not draw."),
        steps: &[en("Click the circle or arc in a view.")],
        inputs: &[en("A circle or arc.")],
        creates: en("Two chain lines crossing at the centre; one undo step. They follow the circle after Update."),
        shortcuts: NONE,
        tips: en("Generate Center Lines in View Properties draws all of them at once."),
        dev: annot_dev("commands::drawing_annots::AxisTool::center"),
    },
    ToolHelp {
        id: "drw_area_fill",
        summary: en("Hatches or fills a closed area of a view or the sheet, found from a click inside it, or a polygon of corners."),
        when: en("To mark an area that is not a cut face: a knurl, a contact zone, a face to be coated."),
        steps: &[
            en("Click inside an area closed by the view's visible edges or 2D lines, circles and arcs: the smallest one around the click is filled, the islands inside it (a hole seen end-on) left out."),
            en("With Fill by: Corners, click the corners instead (a click near the end of a line or a centre lands on it), then the first corner again, or OK."),
        ],
        inputs: &[en("Fill by: area clicked inside or corners. Fill: hatching (angle 45°, spacing 2.5 mm) or solid.")],
        creates: en("The area in the view whose frame holds the click, else on the sheet; one undo step. Annotation Properties changes its hatching later."),
        shortcuts: NONE,
        tips: en("Its outline is taken once, as fixed points: it does not follow the model after Update. A click where the edges do not close fills nothing."),
        dev: annot_dev("commands::drawing_annots::GeometryTool (Shape::AreaFill)"),
    },
    ToolHelp {
        id: "drw_line",
        summary: en("Draws a line on the sheet or in a view."),
        when: en("For lines the model does not give."),
        steps: &[en("Click its two ends; a click near the end of a line or a centre lands on it.")],
        inputs: &[en("Two points."), en("Line type, Line width and Colour: how it is drawn; the next one starts with them. Annotation Properties changes them later.")],
        creates: en("A line in the view whose frame holds the first click, else on the sheet; one undo step."),
        shortcuts: NONE,
        tips: en("Drag it to move it."),
        dev: annot_dev("commands::drawing_annots::GeometryTool (Shape::Line)"),
    },
    ToolHelp {
        id: "drw_circle",
        summary: en("Draws a circle on the sheet or in a view."),
        when: en("For circles the model does not give."),
        steps: &[en("Click the centre, then a point of the circle.")],
        inputs: &[en("Two points.")],
        creates: en("A circle in the view whose frame holds the first click, else on the sheet; one undo step."),
        shortcuts: NONE,
        tips: en("Clicks near the end of a line or a centre land on it."),
        dev: annot_dev("commands::drawing_annots::GeometryTool (Shape::Circle)"),
    },
    ToolHelp {
        id: "drw_arc",
        summary: en("Draws an arc on the sheet or in a view."),
        when: en("For arcs the model does not give."),
        steps: &[en("Click the centre, the start, then the end: the arc runs counter-clockwise.")],
        inputs: &[en("Three points; the start gives the radius.")],
        creates: en("An arc in the view whose frame holds the first click, else on the sheet; one undo step."),
        shortcuts: NONE,
        tips: en("Clicks near the end of a line or a centre land on it."),
        dev: annot_dev("commands::drawing_annots::GeometryTool (Shape::Arc)"),
    },
    ToolHelp {
        id: "drw_table",
        summary: en("Puts a table of texts on the sheet."),
        when: en("For revision lists, notes in columns, any table."),
        steps: &[
            en("Set the rows and columns and type the contents: | between cells, ; between rows."),
            en("Click where its upper left corner goes, or OK."),
        ],
        inputs: &[en("Rows, Columns, Contents, First row is a header.")],
        creates: en("A table of the sheet, one undo step; columns fit their widest text."),
        shortcuts: NONE,
        tips: en("Drag it to move it; Delete removes it."),
        dev: annot_dev("commands::drawing_annots::TableTool"),
    },
    ToolHelp {
        id: "drw_bom",
        summary: en("Puts the bill of material of a product view on the sheet."),
        when: en("On an assembly drawing, to list its parts."),
        steps: &[
            en("Click the view of the product (taken at once when it is the only one)."),
            en("Click where the list's lower left corner goes, or OK to stand it on the title block."),
        ],
        inputs: &[en("A view of an open product."), BOM_LOOK],
        creates: en("A table of the sheet with a row per part or product at the product's first level: number, part number, quantity, type. The number is the one Generate Numbering gave in the product, else the place. Update takes the rows again when the product changed."),
        shortcuts: NONE,
        tips: en("Recapitulation adds a second table above it: every part at every level with its total quantity. Table Properties adds columns of your own. Generate Balloons numbers the balloons as the rows. What is switched off or not in lists (Component State) has no row."),
        dev: annot_dev("commands::drawing_bills::BomTool"),
    },
    ToolHelp {
        id: "drw_generate_balloons",
        summary: en("Puts a balloon on every component of a product view, numbered as the bill of material."),
        when: en("After the views and the bill of material of an assembly drawing."),
        steps: &[en("Click the view of the product (or select it first, or click OK when it is the only one).")],
        inputs: &[en("A view of an open product.")],
        creates: en("One balloon per row, on the longest visible edge of a component of the row, 15 mm outwards; one undo step. Rows that already have a balloon in the view are left."),
        shortcuts: NONE,
        tips: en("The balloons follow their edges after Update; drag them where they read best."),
        dev: annot_dev("commands::drawing_bills::GenerateBalloons"),
    },
    ToolHelp {
        id: "drw_generate_dimensions",
        summary: en("Puts the 3D dimensions of a part or product on its views: the dimensional constraints of sketches, the values of features, the offsets and angles of a product."),
        when: en("After the views of a part, to dimension it as it was designed instead of picking every edge."),
        steps: &[
            en("Click Generate Dimensions. Select the views to dimension on the sheet or in the tree (a second click takes one out); leave the box empty for every view of the sheet."),
            en("Choose what to generate from and which sorts of dimensions. Click OK."),
        ],
        inputs: &[en("Views (none: all views of the active sheet that show a part or product). Sketch constraints: lengths, distances, radii, diameters and angles of the sketches; a distance to the axis of a shaft or groove as a diameter. Feature values: the limits of a pad or pocket of type Dimension, a hole's diameters and depths, the radius of a fillet, a chamfer, the spacings of a rectangular pattern. Dimensions of the parts: those of every part of a product, once each. Lengths, Radii, diameters and chamfers, Angles: the sorts wanted. Also on hidden edges: where no edge in sight stands for it. Sizes over all: the length, width and height of a part that no dimension gives. Also construction and centres of arcs: what only holds a sketch and nobody makes or measures. The rows are kept for the next run.")],
        creates: en("Associative dimensions on the edges that stand for what each 3D dimension measures, one undo step; the status bar says how many of how many, and names those left out with the reason. Each 3D dimension goes into the first view (in sheet order) that shows it true size, once per drawing; a dimension is kept only when it measures the 3D value. Lengths go outside the view in even rows, the short ones inside; radii and diameters beside their circle, all clear of each other, of the frame and of the names of the views. One without a free place is left out and told; an arc or circle whose size the sketch does not give gets its radius or diameter; one that a view shows at several places says how many (4x R5, 2x Ø25 for two steps of a shaft). Lengths from a sketch axis that lies off the part are measured from the nearest face among them instead, with the values that go with it and without their tolerances."),
        shortcuts: NONE,
        tips: en("Running it again adds only what is new: each generated dimension keeps the name of its 3D dimension (Sketch.1\\Length.3, Pad.1\\FirstLimit). A dimension whose edges are hidden in every view is not generated; turn hidden lines on, or add a view. A product view takes the product's own Offset and Angle constraints."),
        dev: gen_dev("commands::drawing_generate::GenerateDims, drawing_generate::{design_dims, generate}"),
    },
    ToolHelp {
        id: "drw_generate_dimensions_step",
        summary: en("Generates the part's dimensions one at a time, to keep or skip each."),
        when: en("When only some of the 3D dimensions belong on the drawing."),
        steps: &[
            en("Select the views first if not all of the sheet's are wanted, then click Generate Dimensions Step by Step. The first dimension appears on its view, selected; the dialog names it."),
            en("Next keeps it and shows the next one; Skip takes it away and shows the next. OK stops and keeps the kept ones and the one shown; Cancel takes them all back."),
        ],
        inputs: &[en("The views selected before (none: every view of the sheet that shows a part).")],
        creates: en("The dimensions kept, one undo step."),
        shortcuts: NONE,
        tips: en("The dialog counts the dimensions kept and left."),
        dev: gen_dev("commands::drawing_generate::GenerateStep"),
    },
    ToolHelp {
        id: "drw_text_leader",
        summary: en("Writes a text on a leader that points at an edge."),
        when: en("For a note that must point at something: a surface, a hole, an edge."),
        steps: &[
            en("Click the edge the leader points to."),
            en("Type the text; click where the text goes, or OK."),
        ],
        inputs: &[en("An edge of a view; Text; Frame."), HEIGHT_ROW],
        creates: en("A text of the view with a leader; one undo step. The leader follows its edge after Update."),
        shortcuts: NONE,
        tips: en("Text does the same when its first click is on an edge."),
        dev: annot_dev("commands::drawing_annots::NoteTool::text_with_leader"),
    },
    ToolHelp {
        id: "drw_flag_note",
        summary: en("Writes a short note in a flag on a leader."),
        when: en("For revision marks and short references that must stand out."),
        steps: &[
            en("Click the edge the leader points to."),
            en("Type the note; click where the flag goes, or OK."),
        ],
        inputs: &[en("An edge of a view; Text; Frame (Flag by default)."), HEIGHT_ROW],
        creates: en("A framed text of the view with a leader; one undo step."),
        shortcuts: NONE,
        tips: en("Note Properties changes its text later."),
        dev: annot_dev("commands::drawing_annots::NoteTool::flag_note"),
    },
    ToolHelp {
        id: "drw_arrow",
        summary: en("Draws a free arrow."),
        when: en("To point at something a leader cannot: a direction, a view, a zone."),
        steps: &[en("Click where the arrow starts, then where its head goes.")],
        inputs: &[en("Two points.")],
        creates: en("An arrow of the view whose frame holds the first click (it moves with the view), else of the sheet; one undo step."),
        shortcuts: NONE,
        tips: en("Drag it to move it; Delete removes it."),
        dev: annot_dev("commands::drawing_marks::ArrowTool"),
    },
    ToolHelp {
        id: "drw_datum_target",
        summary: en("Puts a datum target (ISO 5459) on an edge or a vertex: a point or a circular area."),
        when: en("When a datum is set up on a few points or small areas of a rough surface."),
        steps: &[
            en("Click the edge or vertex of the target."),
            en("Set the label (A1) and, for an area, its diameter and size text."),
            en("Click where the label circle goes, or OK."),
        ],
        inputs: &[en("An edge or vertex of a view; Label; Area size; Area diameter (0: a point).")],
        creates: en("A divided circle with the label on a leader, and a cross or a hatched circle on the target; one undo step. It follows the edge after Update."),
        shortcuts: NONE,
        tips: en("Datum Feature names the datum the targets make up."),
        dev: annot_dev("commands::drawing_marks::DatumTargetTool"),
    },
    ToolHelp {
        id: "drw_weld",
        summary: en("Puts a welding symbol (ISO 2553) on the edge of a joint."),
        when: en("On a weldment drawing, to say which weld each joint gets."),
        steps: &[
            en("Click the edge of the joint."),
            en("Set the weld, its side, size and length, the finish and the other marks."),
            en("Click where the reference line goes, or OK."),
        ],
        inputs: &[en("Weld of the product: the number of a weld made with Weld in the product; kind, size, pieces, process and the other marks are then that one's and follow it on Update, only the side is chosen here. 0: all is typed."), en("An edge of a view; Weld (fillet, square, V, bevel, spot); Side (arrow side, other side, both sides); Size; Length; Finish (flush, convex, concave); Weld all around; Field weld; Process (tail).")],
        creates: en("An arrow, a reference line with its dashed line, the weld symbol and its texts; one undo step. It follows the edge after Update."),
        shortcuts: NONE,
        tips: en("The tail shows only when a process is given."),
        dev: annot_dev("commands::drawing_marks::WeldTool"),
    },
    ToolHelp {
        id: "drw_coord_dim",
        summary: en("Writes the coordinates of a vertex in its view."),
        when: en("To give a point's place from the part's origin, as a drawing for a machine wants."),
        steps: &[
            en("Click a vertex or a circle's centre in a view."),
            en("Click where the coordinates go, or OK."),
        ],
        inputs: &[en("A vertex of a view.")],
        creates: en("\"(x, y)\" on a leader, in the view's plane from the model's origin; one undo step. Update takes the values again."),
        shortcuts: NONE,
        tips: en("In the Chamfer and Thread dimension button."),
        dev: annot_dev("commands::drawing_marks::CoordinateTool"),
    },
    ToolHelp {
        id: "drw_hole_table",
        summary: en("Lists the holes a view shows end on in a table, and tags them in the view."),
        when: en("For a plate with many holes: one table instead of a dimension per hole."),
        steps: &[
            en("Select the view (its box in the dialog, or a click in its frame)."),
            en("To measure from a vertex, make Origin active and click it."),
            en("Click where the table's top left corner goes, or OK to put it beside the view."),
        ],
        inputs: &[en("A view of a part or product; Origin (default: the model's origin)."), en("Lists: place and diameter; all of each hole (depth, thread, fit, counterbore) as its feature says; or one row for each kind of hole with how many there are.")],
        creates: en("A table of the sheet: label, X, Y and diameter per hole, labels A1, A2 per size; the labels stand beside the holes in the view. Update finds the holes again."),
        shortcuts: NONE,
        tips: en("Concentric circles (a counterbore) are one hole of the smallest diameter."),
        dev: annot_dev("commands::drawing_marks::HoleTableTool"),
    },
    ToolHelp {
        id: "drw_table_properties",
        summary: en("Changes a table: the cells of a typed one; the recapitulation and columns of your own of a bill of material."),
        when: en("To add a material or a supplier column, or to show the total of every part."),
        steps: &[
            en("Click the table (taken when it is selected)."),
            en("Tick Recapitulation; type the added column titles, comma separated."),
            en("Type their texts, a line per part: Part number | text | text."),
            en("OK."),
        ],
        inputs: &[en("A bill of material; Recapitulation; Added columns; Added texts."), BOM_LOOK, CELLS_ROW],
        creates: en("The table with its new columns; one undo step. The texts stay with their part when Update changes the rows."),
        shortcuts: NONE,
        tips: en("A part the product no longer has keeps its texts, unseen, until it comes back."),
        dev: annot_dev("commands::drawing_marks::TableProperties"),
    },
    ToolHelp {
        id: "drw_line_up",
        summary: en("Puts lengths on one line, or one after another at an even distance."),
        when: en("When dimensions placed by hand stand at uneven heights, or a whole view is to be put in order."),
        steps: &[
            en("To put a whole view in order: select it, click Line Up and click OK. Or choose in rows round the view under Arrange."),
            en("To put some after another one: click Line Up, then the dimension that stays."),
            en("Click the others; one clicked again is taken out."),
            en("Type how far they are apart on paper (0: all on one line) and click OK."),
        ],
        inputs: &[en("Arrange: after the first one clicked; or in rows round the view, the short ones inside, clear of the texts, the frame and the other views. View: one, or every view of the sheet; when dimensions are clicked, only those move."), en("It stays: the dimension the others follow. Apart on paper: in mm, away from the part; kept for the next time.")],
        creates: en("The dimensions' new places, one undo step. Their texts and values stay."),
        shortcuts: NONE,
        tips: en("After the first one: the dimensions must be lengths of one view that run the same way. In rows: radii, diameters and angles stay, and the distances are those of the settings for new dimensions."),
        dev: dim_dev("commands::dim_arrange::LineUp"),
    },
    ToolHelp {
        id: "drw_copy_format",
        summary: en("Gives dimensions the format of another one: decimals, inches, frame, arrows."),
        when: en("After one dimension was set up the way all should look."),
        steps: &[
            en("Click Copy Format, then the dimension to take the format from."),
            en("Click those to give it to, then OK."),
        ],
        inputs: &[en("Format of: the dimension copied from. Tolerance too: also its tolerance or fit.")],
        creates: en("The dimensions' new format, one undo step. Prefix, value and suffix stay their own."),
        shortcuts: NONE,
        tips: en("Dimension Properties changes one row of many dimensions at once."),
        dev: dim_dev("commands::dim_arrange::CopyFormat"),
    },
];
