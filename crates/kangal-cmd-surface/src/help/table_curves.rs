// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Curve from a Table, of a part and of a sketch
//! (docs/design/table-curve.md).

use super::{en, Dev, ToolHelp};

const FILES: &[&str] = &[
    "crates/kangal-cmd-base/src/commands/table_curve.rs",
    "crates/kangal-model/src/table_curve/mod.rs",
    "crates/kangal-model/src/table_curve/read.rs",
    "crates/kangal-model/src/table_curve/build.rs",
    "crates/kangal-model/src/table_curve/sheet.rs",
    "crates/kangal-model/src/table_curve/on_sketch.rs",
    "crates/kangal-core/src/session_table_curves.rs",
    "crates/kangal-kernel/src/point_curve.rs",
    "crates/kangal-geom/src/bspline/fit_points.rs",
];

const NOTES: &[&str] = &[
    "docs/design/table-curve.md",
    "docs/design/ducts-and-edits.md",
];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "gsd_table_curve",
        summary: en("Draws a curve through the points of a table: read from a file, pasted or typed."),
        when: en("When a shape comes as numbers: the flank of a cam, a measured outline, the sections of a hull, a curve another program calculated."),
        steps: &[
            en("Choose Surface Design and click Curve from Table in WIREFRAME, in the menu of the curves."),
            en("Press Open File... and choose a CSV or text file, or paste the table into the box. The preview shows the curve."),
            en("Set the columns and the unit where they are not right, choose how the curve follows the points and pick the plane it lies on."),
            en("Press OK."),
        ],
        inputs: &[
            en("Table: a point in each line; commas, semicolons, tabs or blanks between the numbers, a point or a comma as the decimal sign. Lines of words at the top are left out by themselves; a line that begins with #, %, ! or // is a remark."),
            en("Columns of X, Y and Z: 0 leaves that coordinate at zero. Unit of the table. Lines to leave out at the top, where a heading of numbers has to go."),
            en("Curve: a spline through every point, one smoothed within a tolerance (for measured points), or lines from point to point. Closed: it comes back to the first point."),
            en("Corners: at the points with these numbers, wherever the points turn by more than an angle, and at a point given twice in a row. Directions at the start and the end of an open curve: a line, an edge or the normal of a plane."),
            en("A surface over rows of points: one surface through all of them instead of a curve. Points in a row, or 0 when an empty line stands between the rows. Closed holds along the rows, Closed from the last row to the first across them; a degree each way; smoothed within the tolerance or flat between the points as for a curve. Rows of different length are taken."),
            en("Plane: its axes carry the columns, its normal the third; without one the axes of the part do. The place of the table's origin, Scale, the turn about that origin and Turned over."),
        ],
        creates: en("A Curve from Table feature whose result is a wire, in the geometrical set in work. The part keeps the table. One undo step."),
        shortcuts: en("Double-click the feature to change points in the box or to redefine it. X, Y, Z, Scale, Angle, Tolerance and CornerAngle are parameters."),
        tips: en("A curve made from a file follows it: when the file changes the program says so, and Update reads it again and takes the points. The part shows the same curve without the file. A file in a network is read by Update only. Points typed over in the box are the part's own, and the file is followed no more. The row Read says how many points there are and how far a smoothed curve leaves them. At most 10,000 points. Macros and plugins fill the box with the row f_tc_text."),
        dev: Dev {
            code: "commands::table_curve::TableCurveCommand; table_curve::table_curve",
            files: FILES,
            events: "run, press f_tc_open / f_tc_unlink, set_field_text (f_tc_text, f_tc_corners), set_field (f_tc_*), pick, ok; import_file while the dialog is open; Session::linked_files_to_read / linked_file; update",
            data: "FeatureKind::TableCurve(Box<TableCurve { text, file, columns, unit, skip, way, tolerance, closed, corners, corner_angle, start, end, plane, at, scale, angle, mirrored, cam, sheet: Option<TableSheet { per_row, closed, degree }> }>)",
            kernel: "point_curve::point_curve; Bspline::through_points, Bspline::smoothed_points; gsd_surface::through_rows",
            tests: &[
                "crates/kangal-commands/tests/surface/session_table_curve_tests.rs::a_cam_from_a_file_is_extruded_and_follows_the_file",
                "crates/kangal-commands/tests/surface/session_table_curve_tests.rs::a_measured_edge_is_smoothed_between_its_corners",
                "crates/kangal-commands/tests/surface/session_ducts_tests.rs::rows_of_a_table_make_a_surface",
                "crates/kangal-kernel/src/point_curve_tests.rs::a_closed_cam_is_one_periodic_curve",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "sketch_table_curve",
        summary: en("Draws a curve through the points of a table in the sketch and keeps it tied to the table."),
        when: en("When the outline to pad, cut or revolve comes as numbers and the rest of the sketch is drawn around it."),
        steps: &[
            en("Open a sketch and click Curve from Table in the menu of CREATE."),
            en("Press Open File... or paste the table; the curve shows in the sketch."),
            en("Set columns, unit, place, scale and turn, and press OK."),
        ],
        inputs: &[
            en("The rows of Curve from Table of a part, without a plane and a third column: H and V of the sketch carry the two columns."),
        ],
        creates: en("A Curve from Table feature, hidden, before the sketch, and in the sketch the elements that follow it. One undo step."),
        shortcuts: en("Double-click the feature in the tree to change its table; the sketch follows. Isolate cuts the elements loose."),
        tips: en("The elements are held by the table: constrain the rest of the sketch to them. With other points the elements keep their places and constraints as long as the curve keeps its number of pieces; corners or lines that come new are taken with Project 3D Elements. A sketch on a plane tangent to a curved face cannot carry one: make the curve outside and project it."),
        dev: Dev {
            code: "commands::table_curve::TableCurveCommand (in_sketch); table_curve::on_sketch; projection::wire_elements",
            files: FILES,
            events: "run, press f_tc_open, set_field_text (f_tc_text, f_tc_corners), set_field (f_tc_*), ok",
            data: "FeatureKind::TableCurve; Sketch links of LinkKind::Projection to its edges",
            kernel: "point_curve::point_curve",
            tests: &["crates/kangal-commands/tests/surface/session_table_curve_tests.rs::an_outline_goes_into_a_sketch_and_the_pad_follows_its_table"],
            notes: NOTES,
        },
    },
];
