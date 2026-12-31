// SPDX-License-Identifier: AGPL-3.0-or-later
//! The description of the `.kdraw` file (docs/format/kdraw.md): one
//! table of types, from which the field reference of the specification and
//! the JSON Schema are generated (with the machinery of `format/`), and
//! against which tests check what the program writes.

use crate::drawing::{FORMAT_NAME, FORMAT_VERSION};
use crate::format::{f, fields, opt, req, unit, value, Shape, Ty, TypeDef};
use serde_json::Value;

/// The specification and the schema as committed.
pub const SPEC_MD: &str = include_str!("../../../docs/format/kdraw.md");
pub const SCHEMA_JSON: &str = include_str!("../../../docs/format/kdraw.schema.json");

/// The envelope is the first entry; the others follow in reading order.
pub const TYPES: &[TypeDef] = &[
    TypeDef {
        name: "Envelope",
        doc: "The whole file: a JSON object. `format` and `version` tell a reader what it holds; the rest is about the file; `document` is the drawing. The envelope members are those of a part file.",
        shape: Shape::Object(&[
            req("format", Ty::Str, "Always `\"kdraw\"`. A file with another value is not an OpenKangal drawing."),
            req("version", Ty::Uint, "The format version the file was written in. This specification describes version 1."),
            opt("id", Ty::Str, "The permanent id of the document: a UUID in text form, given when the drawing is created and never changed by Save or Save As."),
            opt("origin", Ty::Str, "The `id` of the document this one was copied from. Absent for a document that is not a copy."),
            opt("written_by", Ty::Obj("WrittenBy"), "The program that wrote the file. Informational."),
            opt("created", Ty::Str, "When the document was created: RFC 3339 UTC. The title block shows its date. Absent when the creating platform had no clock."),
            opt("modified", Ty::Str, "When the file was last written, in the same form."),
            opt("revision", Ty::Obj("Revision"), "Reserved for a data management system. Readers keep it verbatim and never interpret it."),
            req("document", Ty::Obj("Drawing"), "The drawing."),
        ]),
    },
    TypeDef {
        name: "WrittenBy",
        doc: "The program that wrote the file.",
        shape: Shape::Object(&[
            req("application", Ty::Str, "Program name, `OpenKangal` for this program."),
            req("version", Ty::Str, "Program version."),
        ]),
    },
    TypeDef {
        name: "Revision",
        doc: "Revision metadata, reserved for a data management system; every member is optional text, kept verbatim.",
        shape: Shape::Object(&[
            opt("label", Ty::Str, "Revision label."),
            opt("author", Ty::Str, "Who made the revision."),
            opt("date", Ty::Str, "When, RFC 3339."),
            opt("comment", Ty::Str, "Change comment."),
            opt("content_hash", Ty::Str, "Hash of the document content. Reserved."),
        ]),
    },
    TypeDef {
        name: "Drawing",
        doc: "The drawing: its sheets and the documents its views show.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The drawing's name. A reader that opens the file names the drawing after the file instead."),
            opt("part_number", Ty::Str, "The drawing number the title block shows, when it is not the name. Absent: the name."),
            opt("description", Ty::Str, "The title the title block shows. Absent: the name."),
            opt("properties", Ty::Map(&Ty::Str), "User properties (name to text). The title block shows `Created by`, `Approved by` and `Revision` from here. Default: none."),
            opt("units", Ty::Str, "The units the document is shown and typed in: `mm`, `m`, `cm`, `in` or `ft-in` (feet with inches). The numbers of the file do not follow it: lengths are always mm. Absent: a program shows it in the units its user has chosen."),
            opt("standard", Ty::Obj("Standard"), "The drafting standard. Default: `Iso`."),
            req("next_id", Ty::Uint, "The id the next sheet or view gets; greater than every sheet and view id in use."),
            req("active_sheet", Ty::Uint, "The `id` of the active sheet: the one new views go on and the canvas shows."),
            req("sheets", Ty::Arr(&Ty::Obj("Sheet")), "The sheets in tree order; at least one."),
            opt("documents", Ty::Arr(&Ty::Obj("Link")), "The part and product documents the views show, each once. Default: none."),
            opt("callouts", Ty::Uint, "How many callout letters (`A`, `B`, ...) were given out to sections, details and auxiliary views; the next view gets the letter after. Default: 0."),
            opt("style", Ty::Obj("DrawingStyle"), "The line widths and letter heights of all sheets. Absent: visible edges 0.5, hidden edges 0.35, other lines 0.25 mm, letters 3.5 mm."),
            opt("words", Ty::Obj("DrawingWords"), "How the values of all views are written. Default: as `DrawingWords` with no member."),
            opt("given", Ty::Arr(&Ty::Obj("GivenSize")), "Sizes the shop knows from elsewhere: the check of the dimensions does not ask for them. Default: none."),
            opt("sheet_notes", Ty::Map(&Ty::Str), "What holds for the whole drawing, by name (`General tolerance`, `Edges`, `Surface`, `Units`, `Copyright` or a name of the user's): a row each on the built-in title block, and what a text says for `<name>`. Default: none."),
            opt("changes", Ty::Arr(&Ty::Obj("Change")), "The list of changes, the oldest first. It is drawn on the title block with the newest next to it. Default: none."),
        ]),
    },
    TypeDef {
        name: "Standard",
        doc: "A drafting standard.",
        shape: Shape::Choice(&[
            unit("Iso", "ISO: first-angle projection by default, ISO 5457 frames, ISO 7200 title block, ISO 128 lines."),
        ]),
    },
    TypeDef {
        name: "Link",
        doc: "A document the views point to. Its identity is `id`; `path` only says where it was last found (the product file's link).",
        shape: Shape::Object(&[
            req("id", Ty::Str, "The permanent `id` of the part or product file."),
            req("kind", Ty::Obj("LinkKind"), "What the document is."),
            req("name", Ty::Str, "The document's name when the drawing was last saved (its file name without the extension)."),
            opt("part_number", Ty::Str, "The document's part number when it is not `name`."),
            opt("path", Ty::Str, "Where the file was when the drawing was last saved: relative to the folder of the drawing file, with `/` between folders; absolute only when no relative path exists. Absent while the document was never saved. A reader looks there first, then for a file with this `id` next to the drawing."),
            opt("revision", Ty::Obj("LinkRevision"), "The revision of the document the drawing was saved against, as in the product file's link: `label` (`B.2`) and `content_hash` (`sha256:` and hex). Written by a vault at check-in; kept as it is otherwise."),
        ]),
    },
    TypeDef {
        name: "LinkRevision",
        doc: "The revision a link was saved against.",
        shape: Shape::Object(&[
            req("label", Ty::Str, "The revision and iteration label of the document pointed to: `B.2`."),
            opt("content_hash", Ty::Str, "The content hash of that document then, with its algorithm prefix."),
        ]),
    },
    TypeDef {
        name: "LinkKind",
        doc: "The kind of a pointed document.",
        shape: Shape::Choice(&[
            unit("part", "A part file (`.kpart`)."),
            unit("product", "A product file (`.kproduct`); a view of it shows every instance placed."),
        ]),
    },
    TypeDef {
        name: "Sheet",
        doc: "One sheet of paper.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id, from the drawing's `next_id` counter (shared with the views), never reused."),
            req("name", Ty::Str, "Its name in the tree (`Sheet.1`), unique in the drawing."),
            opt("paper", Ty::Obj("Paper"), "The paper format. Default: `A0`."),
            opt("orientation", Ty::Obj("Orientation"), "Default: `Landscape`."),
            opt("custom", Ty::Vec2, "Width and height in landscape, mm, of a paper that is none of the formats; used in place of `paper`. Absent: `paper`."),
            opt("no_frame", Ty::Bool, "No frame, grid references and centring marks. Default: false."),
            opt("no_title_block", Ty::Bool, "No title block. Default: false."),
            opt("template", Ty::Obj("SheetTemplate"), "The title block, or frame and title block, read from a file that take the place of the built-in ones. Absent: the built-in ones."),
            opt("scale", Ty::Num, "The scale new views get and the title block shows: paper mm per model mm, greater than 0. Default: 1."),
            opt("projection", Ty::Obj("Projection"), "Where projection views go. Default: `FirstAngle`."),
            opt("views", Ty::Arr(&Ty::Obj("View")), "The views on the sheet, in tree order. Default: none."),
            opt("blocks", Ty::Arr(&Ty::Obj("Block")), "The 2D blocks on the sheet (Insert DXF). Default: none."),
            opt("annotations", Ty::Arr(&Ty::Obj("Annotation")), "Texts and 2D geometry of the sheet itself, sheet mm. Default: none."),
            opt("tables", Ty::Arr(&Ty::Obj("Table")), "Its tables and bills of material. Default: none."),
            opt("notes", Ty::Map(&Ty::Str), "Notes of its title block in place of the drawing's `sheet_notes` of the same name; an empty text takes one away. Default: none."),
        ]),
    },
    TypeDef {
        name: "DrawingStyle",
        doc: "Line widths and letter heights on paper.",
        shape: Shape::Object(&[
            f("thick", Ty::Num, true, "mm", "The width of visible edges, 0.05 to 5. Hidden edges, axes, dimension lines and hatching are half as wide; the frame stays 0.7."),
            f("letters", Ty::Num, true, "mm", "The height of the letters of notes, tables and names of views, 1 to 50."),
            f("dimensions", Ty::Num, false, "mm", "The height of those of dimensions and tolerances. Absent: `letters`."),
            f("arrow", Ty::Num, false, "mm", "The length of an arrow head. Absent: the height of the letters beside it."),
        ]),
    },
    TypeDef {
        name: "Change",
        doc: "A row of the list of changes.",
        shape: Shape::Object(&[
            req("letter", Ty::Str, "What it is called: `A`, `B`, ... or a number."),
            opt("zone", Ty::Str, "The field of the sheet's grid the change is in (`C7`). Default: none."),
            req("text", Ty::Str, "What was changed."),
            opt("date", Ty::Str, "The day, `2026-12-30`. Default: none."),
            opt("who", Ty::Str, "Who changed it. Default: none."),
            opt("approved", Ty::Str, "Who approved it. Default: none."),
            opt("version", Ty::Str, "The revision and iteration in the vault the row was taken from (`B.3`). Absent: typed."),
        ]),
    },
    TypeDef {
        name: "SheetTemplate",
        doc: "A title block or a whole frame read from a DXF file and kept in the sheet. A text that names a field between angle brackets (`<PartNumber>`) is written with its value.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The name of the file it was read from, without folders."),
            opt("whole", Ty::Bool, "It is a frame with its title block, placed where the file has it; the built-in frame is not drawn. Default: false, a title block in the lower right corner of the frame."),
            f("origin", Ty::Vec2, true, "mm", "The lower left corner of its box in the file."),
            f("size", Ty::Vec2, true, "mm", "The size of its box."),
            req("strokes", Ty::Arr(&Ty::Obj("Stroke")), "What it draws, from that corner."),
        ]),
    },
    TypeDef {
        name: "Block",
        doc: "A 2D drawing kept in the sheet (a DXF file inserted): its strokes, in its own millimetres with the lower left corner of their box at the origin.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id, from the drawing's `next_id` counter, never reused."),
            req("name", Ty::Str, "The name of the file it was read from, without folders."),
            f("position", Ty::Vec2, true, "mm", "Where the lower left corner of its box is on the sheet."),
            opt("scale", Ty::Num, "Paper mm per block mm, greater than 0. Default: 1."),
            f("size", Ty::Vec2, true, "mm", "The size of its box, block mm."),
            req("strokes", Ty::Arr(&Ty::Obj("Stroke")), "What it draws."),
        ]),
    },
    TypeDef {
        name: "Stroke",
        doc: "A 2D primitive drawn with a pen.",
        shape: Shape::Object(&[
            req("prim", Ty::Obj("Prim"), "Its geometry."),
            req("pen", Ty::Obj("Pen"), "How it is drawn."),
        ]),
    },
    TypeDef {
        name: "Pen",
        doc: "A pen.",
        shape: Shape::Object(&[
            opt("line", Ty::Obj("LineType"), "The line type. Default: `Continuous`."),
            f("width", Ty::Num, true, "mm", "The line width on paper."),
            opt("color", Ty::Arr(&Ty::Uint), "sRGB red, green and blue, 0 to 255. Default: black."),
        ]),
    },
    TypeDef {
        name: "LineType",
        doc: "An ISO 128 line type.",
        shape: Shape::Choice(&[
            unit("Continuous", "Visible edges, frames, text."),
            unit("Dashed", "Hidden edges."),
            unit("Chain", "Axis and centre lines."),
            unit("Phantom", "Adjacent parts, extreme positions."),
        ]),
    },
    TypeDef {
        name: "Prim",
        doc: "A 2D primitive, in the millimetres of what holds it.",
        shape: Shape::Choice(&[
            fields("Line", &[
                req("a", Ty::Vec2, "Start."),
                req("b", Ty::Vec2, "End."),
            ], "A segment."),
            fields("Arc", &[
                req("center", Ty::Vec2, "Centre."),
                req("radius", Ty::Num, "Radius."),
                req("start", Ty::Num, "Start angle, radians from +x."),
                req("end", Ty::Num, "End angle; the arc runs counter-clockwise from `start`."),
            ], "A circular arc."),
            fields("Circle", &[
                req("center", Ty::Vec2, "Centre."),
                req("radius", Ty::Num, "Radius."),
            ], "A full circle."),
            fields("Polyline", &[
                req("points", Ty::Arr(&Ty::Vec2), "Its points."),
                opt("closed", Ty::Bool, "The last point joins the first. Default: false."),
            ], "A chain of points."),
            fields("Text", &[
                req("at", Ty::Vec2, "The anchor point."),
                f("height", Ty::Num, true, "mm", "The cap height."),
                opt("angle", Ty::Num, "Radians, counter-clockwise from +x. Default: 0."),
                opt("anchor", Ty::Obj("Anchor"), "Which point of the text `at` is. Default: `BottomLeft`."),
                req("text", Ty::Str, "One line of text."),
            ], "A line of text."),
            fields("Area", &[
                req("loops", Ty::Arr(&Ty::Arr(&Ty::Vec2)), "The outer loop, then the holes."),
                opt("pattern", Ty::Vec2, "Hatch angle (radians) and spacing (mm). Absent: a solid fill."),
            ], "A filled or hatched area."),
        ]),
    },
    TypeDef {
        name: "Anchor",
        doc: "Which point of a text its anchor is.",
        shape: Shape::Choice(&[
            unit("BottomLeft", "The left end of the baseline."),
            unit("BottomCenter", "The middle of the baseline."),
            unit("Center", "The middle of the text."),
            unit("TopLeft", "The upper left corner."),
        ]),
    },
    TypeDef {
        name: "DrawingWords",
        doc: "How the values of a drawing are written, where a dimension does not say otherwise.",
        shape: Shape::Object(&[
            opt("decimals", Ty::Uint, "Decimals of values, at most 6. Absent: those of the units."),
            opt("keep_zeros", Ty::Bool, "Trailing zeros are written (`25.00`). Default: false."),
            opt("comma", Ty::Bool, "The decimal sign is a comma. Default: false."),
            opt("inches", Ty::Uint, "Lengths are also written in inches, in brackets, with this many decimals. Absent: not."),
            opt("arrow", Ty::Obj("DimArrow"), "The ends of the dimension lines that say `Open` or nothing. Absent: `Open`."),
            f("gap", Ty::Num, false, "mm", "Paper between the outline and an extension line. Absent: as the letters are high."),
            f("overrun", Ty::Num, false, "mm", "Paper an extension line runs past the dimension line. Absent: as the letters are high."),
        ]),
    },
    TypeDef {
        name: "GivenSize",
        doc: "A size that is given elsewhere than on the drawing.",
        shape: Shape::Object(&[
            req("source", Ty::Str, "The `id` of the document it is a size of."),
            req("what", Ty::Obj("GivenWhat"), "Which size."),
        ]),
    },
    TypeDef {
        name: "GivenWhat",
        doc: "Which size of a document.",
        shape: Shape::Choice(&[
            fields("Place", &[
                req("along", Ty::Vec3, "A unit direction of the model."),
                f("at", Ty::Num, true, "mm", "How far along it, from the origin of the model."),
            ], "Where something lies along a direction."),
            value("Radius", Ty::Num, "All rounds of this radius, mm."),
        ]),
    },
    TypeDef {
        name: "Dimension",
        doc: "A dimension of a view. It refers to projected edges, not to 2D points, and is kept in the view plane.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id, from the drawing's `next_id` counter, never reused."),
            req("kind", Ty::Obj("DimKind"), "What it measures."),
            req("refs", Ty::Arr(&Ty::Obj("GeomRef")), "What it measures, in order: one line (its length), one circle or arc, two references (their distance or angle), or the points of a chain."),
            f("at", Ty::Vec2, true, "mm", "A point the dimension line (a radius's text) passes through, view plane."),
            opt("prefix", Ty::Str, "Written before the value (`2x`). Default: none (`R` and `Ø` are added by the kind)."),
            opt("value", Ty::Str, "Written in place of the measured value. Default: the measured value."),
            opt("suffix", Ty::Str, "Written after the value. Default: none."),
            opt("below", Ty::Str, "Written under the dimension line. Default: none."),
            opt("tolerance", Ty::Obj("DimTolerance"), "Default: `None`."),
            opt("arrow", Ty::Obj("DimArrow"), "Default: `Open`."),
            opt("look", Ty::Obj("DimLook"), "How it is written beyond its text. Default: as `DimLook` with no member."),
            opt("lost", Ty::Bool, "A reference was not found when the view was last projected: drawn where it last was. Default: false."),
            opt("text_shift", Ty::Num, "How far its text is slid along the dimension line from the middle, mm, view plane. Default: the middle."),
            opt("generated", Ty::Str, "The 3D dimension Generate Dimensions made it from (`Sketch.1\\Length.3`, `Pad.1\\FirstLimit`), so it is not generated twice. Default: placed by hand."),
            opt("gaps", Ty::Arr(&Ty::Obj("DimGap")), "The stretches of its extension lines that are not drawn. Default: none."),
            opt("above", Ty::Str, "Written over the value. Default: none."),
            opt("count", Ty::Uint, "How many rounds like its own the view showed when last projected; more than one is written before the value (`4x`). Absent: not counted."),
            opt("was", Ty::Str, "What it said before the model changed, until somebody confirms the new value. Absent: nothing to confirm."),
        ]),
    },
    TypeDef {
        name: "DimGap",
        doc: "A stretch of an extension line that is not drawn.",
        shape: Shape::Object(&[
            req("line", Ty::Uint, "The line of which measured point, in their order, from 0."),
            f("from", Ty::Num, true, "mm", "Where it begins, from the measured point towards the dimension line, view plane."),
            f("to", Ty::Num, true, "mm", "Where it ends."),
        ]),
    },
    TypeDef {
        name: "DimLook",
        doc: "How a dimension is written.",
        shape: Shape::Object(&[
            opt("decimals", Ty::Uint, "Decimals of the value, at most 6. Absent: 2."),
            opt("keep_zeros", Ty::Bool, "Trailing zeros are written (`25.00`). Default: false."),
            opt("inches", Ty::Uint, "The length is also written in inches, in brackets, with this many decimals. Absent: not."),
            opt("frame", Ty::Obj("ValueFrame"), "Default: `None`."),
            opt("arrows", Ty::Obj("ArrowSide"), "Default: `Auto`."),
            opt("chamfer", Ty::Obj("ChamferForm"), "How a chamfer reads. Default: `LengthAngle`."),
            opt("slope", Ty::Obj("SlopeForm"), "How a slope or a taper reads. Default: `Ratio`."),
            opt("half", Ty::Bool, "Drawn half: one arrow at the first reference, the line ending past the middle. Default: false; a length to a point the view does not show is drawn so in any case."),
            opt("spacing", Ty::Num, "Paper mm between the lines of a stacked dimension. Absent: 7."),
            opt("slant", Ty::Num, "The angle of the extension lines of a length to its dimension line, degrees, 20 to 160. Absent: square to it."),
            opt("no_extension", Ty::Arr(&Ty::Bool), "Two members: the first, the second extension line is not drawn. Default: both are."),
            opt("beside", Ty::Bool, "The text stands beside the dimension line, on a leader from it. Default: false."),
            opt("radius", Ty::Obj("RadiusLine"), "Default: `Auto`."),
            opt("one_unit", Ty::Bool, "Not written in the second unit of the drawing (`DrawingWords`). Default: false."),
        ]),
    },
    TypeDef {
        name: "RadiusLine",
        doc: "How the line of a radius runs.",
        shape: Shape::Choice(&[
            unit("Auto", "From the centre when the text is inside the arc, else outside it."),
            unit("Centre", "From the centre."),
            unit("Arrow", "Only the end with the arrow."),
            unit("Kinked", "Bent twice: the centre is too far away to be shown."),
        ]),
    },
    TypeDef {
        name: "ValueFrame",
        doc: "What a value is written in.",
        shape: Shape::Choice(&[
            unit("None", "Nothing."),
            unit("Exact", "A box: a theoretically exact dimension."),
            unit("Reference", "Parentheses: for reference only."),
        ]),
    },
    TypeDef {
        name: "ArrowSide",
        doc: "Where the arrows of a dimension are.",
        shape: Shape::Choice(&[
            unit("Auto", "Between the extension lines when they fit, else outside."),
            unit("Inside", "Between them."),
            unit("Outside", "Outside them."),
        ]),
    },
    TypeDef {
        name: "ChamferForm",
        doc: "How a chamfer reads.",
        shape: Shape::Choice(&[
            unit("LengthAngle", "`2 × 45°`."),
            unit("LengthLength", "`2 × 3`."),
            unit("Length", "`2`."),
            unit("Angle", "`45°`."),
        ]),
    },
    TypeDef {
        name: "SlopeForm",
        doc: "How a slope or a taper reads.",
        shape: Shape::Choice(&[
            unit("Ratio", "`1:10`."),
            unit("Percent", "`10 %`."),
            unit("Angle", "`5.71°`."),
        ]),
    },
    TypeDef {
        name: "GeomRef",
        doc: "A reference to a projected edge of the view.",
        shape: Shape::Object(&[
            req("edge", Ty::Arr(&Ty::Uint), "The solid and the B-rep edge it is the projection of (`source` of a `CachedEdge`)."),
            opt("point", Ty::Obj("RefPoint"), "The point of it that counts. Absent: the whole edge (a line's length, a circle's radius; a line's middle and a circle's centre where a point is needed)."),
            req("last", Ty::Obj("CachedPrim"), "Its geometry when it was last found, view plane: drawn while lost, and matched when the edges are numbered anew."),
            opt("among", Ty::Uint, "How many edges the view showed when it was last found: while it shows as many, `edge` still is the number of the same one; else the only edge like `last` near it is taken. Absent: not known, and `edge` counts."),
            opt("crossing", Ty::Obj("GeomRef"), "A second line: what counts is the point where the two would meet. Absent: this edge alone."),
        ]),
    },
    TypeDef {
        name: "RefPoint",
        doc: "A point of an edge.",
        shape: Shape::Choice(&[
            unit("Start", "A line's or arc's start."),
            unit("End", "A line's or arc's end."),
            unit("Mid", "A line's middle."),
            unit("Center", "A circle's or arc's centre."),
            unit("Left", "The point of a circle or an arc farthest to the left, view plane."),
            unit("Right", "Farthest to the right."),
            unit("Bottom", "Lowest."),
            unit("Top", "Highest."),
        ]),
    },
    TypeDef {
        name: "DimKind",
        doc: "What a dimension measures.",
        shape: Shape::Choice(&[
            fields("Linear", &[opt("orientation", Ty::Obj("DimOrientation"), "Default: `Auto`.")], "A length (one line) or a distance (two references; between parallel lines and from a point to a line it is measured square to the line)."),
            unit("Angle", "The angle between two lines; `at` is in the angle measured."),
            unit("Radius", "The radius of a circle or arc."),
            unit("Diameter", "The diameter of a circle or arc."),
            unit("Chamfer", "A chamfer line, length x angle against a second, reference line (absent: the view's x)."),
            unit("Slope", "How much a line rises against a second, reference line (absent: the view's x)."),
            unit("Taper", "The taper of the cone two lines are the outlines of: the change of its diameter over its length."),
            unit("Curve", "The length of an arc, a circle or another curve along it, as projected."),
            fields("Chained", &[opt("orientation", Ty::Obj("DimOrientation"), "Default: `Auto`.")], "Each pair of neighbouring points, on one line."),
            fields("Cumulated", &[opt("orientation", Ty::Obj("DimOrientation"), "Default: `Auto`.")], "Every point from the first, on one line with running values."),
            fields("Stacked", &[opt("orientation", Ty::Obj("DimOrientation"), "Default: `Auto`.")], "Every point from the first, each on its own line, 7 mm of paper apart."),
        ]),
    },
    TypeDef {
        name: "DimOrientation",
        doc: "The direction a linear dimension measures in.",
        shape: Shape::Choice(&[
            unit("Auto", "From `at`: beyond the points in y horizontal, in x vertical, else along the points."),
            unit("Horizontal", "Along the view's x."),
            unit("Vertical", "Along the view's y."),
            unit("Aligned", "Along the line through the points."),
        ]),
    },
    TypeDef {
        name: "DimTolerance",
        doc: "The tolerance written with a dimension.",
        shape: Shape::Choice(&[
            unit("None", "None."),
            value("Symmetric", Ty::Num, "Plus-minus this value."),
            fields("Deviations", &[
                req("upper", Ty::Num, "Upper deviation."),
                req("lower", Ty::Num, "Lower deviation, not above `upper`."),
            ], "Upper and lower deviations after the value."),
            fields("Limits", &[
                req("upper", Ty::Num, "Upper deviation."),
                req("lower", Ty::Num, "Lower deviation."),
            ], "The two limits written in place of the value."),
            fields("Class", &[
                req("class", Ty::Str, "An ISO 286 class (`H7`) or fit (`H7/g6`)."),
                opt("values", Ty::Bool, "Write the deviations of the first class after it. Default: false."),
            ], "An ISO 286 class or fit."),
        ]),
    },
    TypeDef {
        name: "DimArrow",
        doc: "How the ends of a dimension line are marked.",
        shape: Shape::Choice(&[
            unit("Open", "Two strokes."),
            unit("Filled", "A filled triangle."),
            unit("Closed", "An unfilled triangle."),
            unit("Oblique", "A 45-degree stroke."),
            unit("Dot", "A filled dot."),
            unit("None", "No mark."),
        ]),
    },
    TypeDef {
        name: "GdtNote",
        doc: "A geometrical tolerance frame (ISO 1101) or a datum feature indicator of a view.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id, from the drawing's `next_id` counter, never reused."),
            req("kind", Ty::Obj("NoteKind"), "What it says."),
            req("attach", Ty::Obj("Attach"), "What it points at."),
            f("at", Ty::Vec2, true, "mm", "Where it is, view plane: a frame's lower left corner, a datum square's centre."),
            opt("lost", Ty::Bool, "What it is attached to was not found when the view was last projected. Default: false."),
        ]),
    },
    TypeDef {
        name: "FrameLine",
        doc: "The second line of a feature control frame.",
        shape: Shape::Object(&[
            req("characteristic", Ty::Str, "As the first line's."),
            opt("diameter_zone", Ty::Bool, "The zone is a cylinder. Default: false."),
            req("value", Ty::Str, "The tolerance as written."),
            opt("datums", Ty::Arr(&Ty::Str), "Its datums. Default: none."),
            opt("marks", Ty::Arr(&Ty::Str), "As the first line's. Default: none."),
        ]),
    },
    TypeDef {
        name: "NoteKind",
        doc: "What a note says.",
        shape: Shape::Choice(&[
            fields("Frame", &[
                req("characteristic", Ty::Str, "`Straightness`, `Flatness`, `Roundness`, `Cylindricity`, `LineProfile`, `SurfaceProfile`, `Parallelism`, `Perpendicularity`, `Angularity`, `Position`, `Concentricity`, `Symmetry`, `CircularRunout` or `TotalRunout`."),
                opt("diameter_zone", Ty::Bool, "The zone is a cylinder (Ø before the value). Default: false."),
                req("value", Ty::Str, "The tolerance as written (`0.05`)."),
                opt("datums", Ty::Arr(&Ty::Str), "Primary, secondary and tertiary datums (`A`, `A-B`, `A(M)` with its material modifier). Default: none."),
                opt("modifier", Ty::Str, "The material condition of the tolerance: `M` (maximum) or `L` (least). Default: none."),
                opt("all_around", Ty::Bool, "It holds all around the outline shown: a circle on the leader's knee. Default: false."),
                opt("second", Ty::Obj("FrameLine"), "A second line under the first. Default: none."),
                opt("marks", Ty::Arr(&Ty::Str), "What follows the value: `P10` (projected zone and its length), `F` (free state), `T` (tangent plane), `U0.1` (uneven zone and its offset), each letter in a circle, and `CZ` (common zone). Default: none."),
                opt("ball_zone", Ty::Bool, "The zone is a ball (SØ before the value). Default: false."),
                opt("above", Ty::Str, "A text over the frame (`4x`). Default: none."),
                opt("below", Ty::Str, "A text under it. Default: none."),
            ], "A feature control frame."),
            fields("Datum", &[
                req("letter", Ty::Str, "Its letter."),
            ], "A datum feature indicator."),
            fields("Said", &[
                req("text", Ty::Str, "What it says; a line break starts a new line."),
            ], "A size, a surface texture or a text of the part, as written there."),
        ]),
    },
    TypeDef {
        name: "Attach",
        doc: "What a note points at.",
        shape: Shape::Choice(&[
            fields("Edge", &[
                req("edge", Ty::Obj("GeomRef"), "The edge."),
                req("near", Ty::Vec2, "The point of the edge it points at, view plane (the nearest point of the edge to it)."),
            ], "An edge of the view."),
            value("Dimension", Ty::Uint, "A dimension of the same view, by id: the middle of its line, else its `at`."),
            fields("Part", &[
                req("note", Ty::Uint, "The id of the note in the part (`notes` of the part file)."),
                req("at", Ty::Vec2, "Where it points, view plane, as the part had it last."),
            ], "A note of the part the view shows. What it says comes from the part; only its place is the drawing's own."),
        ]),
    },
    TypeDef {
        name: "Annotation",
        doc: "A text, balloon, symbol or 2D element of a view (view plane, model mm) or of a sheet (sheet mm).",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id, from the drawing's `next_id` counter, never reused."),
            req("kind", Ty::Obj("AnnotKind"), "What it is."),
            f("at", Ty::Vec2, true, "mm", "Where its text or symbol is, in its owner's plane. Lines between edges and 2D geometry do not use it."),
            opt("lost", Ty::Bool, "An edge it refers to was not found when the view was last projected: drawn where it last was. Default: false."),
            opt("pen", Ty::Obj("Pen"), "What a line, a circle or an arc is drawn with. Absent: as a visible edge."),
        ]),
    },
    TypeDef {
        name: "AnnotKind",
        doc: "What an annotation is. Angles are counter-clockwise from the plane's x.",
        shape: Shape::Choice(&[
            fields("Text", &[
                req("text", Ty::Str, "The text; a line break starts a new line."),
                opt("leader", Ty::Obj("Target"), "What its leader points at; the text sits on the leader's shoulder at `at`. Absent: no leader, the first baseline starts at `at`."),
                opt("frame", Ty::Obj("TextFrame"), "The frame round it. Default: `None`."),
                opt("links", Ty::Map(&Ty::Str), "The values its `<name>`s show, as last taken from the view's 3D: a design dimension (`Pad.1\\FirstLimit`), a user parameter or a property (`PartNumber`) to its written value. A name without a value is written as typed. Default: none."),
                opt("height", Ty::Num, "The height of its letters, paper mm. Default: 0, the drawing's text height."),
                opt("width", Ty::Num, "How wide it may be, paper mm: a line that is longer is broken between words. Default: 0, broken only where the text is."),
            ], "A text."),
            fields("Balloon", &[
                req("text", Ty::Str, "Its number."),
                req("target", Ty::Obj("Target"), "What its leader points at."),
                opt("part", Ty::Str, "The part whose number it shows, as `key` of a BomRow: Update writes the number the product holds for it. Absent: the text was typed and stays."),
                opt("more", Ty::Arr(&Ty::Obj("BalloonPart")), "Further numbers on the same leader, each in a circle beside the last, away from the part. Default: none."),
            ], "A balloon (ISO 6433) centred at `at`."),
            fields("Roughness", &[
                opt("process", Ty::Obj("Process"), "Default: `Any`."),
                req("a", Ty::Str, "The requirement (`Ra 1.6`)."),
                opt("c", Ty::Str, "The manufacturing method. Default: none."),
                opt("all_around", Ty::Bool, "For all surfaces around the outline. Default: false."),
                req("target", Ty::Obj("Target"), "The edge of the surface; the symbol stands on its target point, square to the edge, on the side of `at`."),
                opt("leader", Ty::Bool, "The symbol stands upright at `at` and a leader runs to the target. Default: false."),
                opt("b", Ty::Str, "A second requirement under the first. Default: none."),
                opt("d", Ty::Str, "The lay of the surface (`=`, `X`, `M`). Default: none."),
                opt("e", Ty::Str, "The machining allowance, mm. Default: none."),
            ], "A surface texture symbol (ISO 1302)."),
            fields("GeneralRoughness", &[
                opt("process", Ty::Obj("Process"), "Default: `Any`."),
                opt("a", Ty::Str, "The requirement. Default: none, the one most symbols of the sheet have."),
            ], "The surface symbol for the whole sheet, its foot at `at`; the other values in use on the sheet follow in brackets. Of a sheet only."),
            fields("HoleRing", &[
                req("holes", Ty::Arr(&Ty::Obj("GeomRef")), "The circles of the holes, three at least."),
            ], "The ring nearest to the centres of the holes, with a stroke across it at each; the holes have no centre lines of their own then."),
            fields("Arrow", &[
                req("from", Ty::Vec2, "Its tail, mm; the head is at `at`."),
            ], "A free arrow."),
            fields("DatumTarget", &[
                req("label", Ty::Str, "The datum letter and target number (`A1`)."),
                opt("area", Ty::Str, "The size of a target area written above the label (`Ø6`). Default: none."),
                opt("radius", Ty::Num, "The radius of a circular target area, mm; 0: a target point (a cross). Default: 0."),
                req("target", Ty::Obj("Target"), "Where the target is."),
            ], "A datum target (ISO 5459): the divided label circle at `at` on a leader."),
            fields("Weld", &[
                opt("weld", Ty::Obj("WeldKind"), "Default: `Fillet`."),
                opt("side", Ty::Obj("WeldSide"), "Default: `Arrow`."),
                opt("size", Ty::Str, "Written before the symbol (`a5`). Default: none."),
                opt("length", Ty::Str, "Written after the symbol (`4x50`). Default: none."),
                opt("finish", Ty::Obj("WeldFinish"), "The shape of the weld's face. Default: `None`."),
                opt("all_around", Ty::Bool, "Welded all around: a circle at the elbow. Default: false."),
                opt("field", Ty::Bool, "Welded on site: a flag at the elbow. Default: false."),
                opt("tail", Ty::Str, "The process in the tail (`111`). Default: none, no tail."),
                opt("seam", Ty::Uint, "The `number` of the weld of the product it stands for: all but `side` and `target` is as last taken from that. Absent: typed."),
                req("target", Ty::Obj("Target"), "The joint the arrow points at."),
            ], "A welding symbol (ISO 2553); the reference line starts at `at`."),
            fields("Coordinate", &[
                req("target", Ty::Obj("Target"), "The point, a vertex of the view."),
            ], "The point's coordinates in its view's plane, `(x, y)` on a leader at `at`."),
            fields("HoleNote", &[
                req("target", Ty::Obj("Target"), "The circle or the outline of the hole."),
                opt("look", Ty::Obj("HoleNoteLook"), "What it writes. Default: as `HoleNoteLook` with no member."),
                req("hole", Ty::Obj("HoleData"), "The hole as last taken from the view's 3D."),
                opt("was", Ty::Str, "What it said before the hole changed, until somebody confirms it. Absent: nothing to confirm."),
            ], "All the shop needs of a hole, in lines at `at`, made from `hole`."),
            fields("AxisLine", &[
                req("a", Ty::Obj("GeomRef"), "One line."),
                req("b", Ty::Obj("GeomRef"), "The other."),
            ], "The axis halfway between two lines, run 3 mm of paper past their ends."),
            fields("CenterLine", &[
                req("circle", Ty::Obj("GeomRef"), "The circle or arc."),
            ], "The centre lines of a circle or arc."),
            fields("AreaFill", &[
                req("points", Ty::Arr(&Ty::Vec2), "The corners of the polygon, mm."),
                opt("pattern", Ty::Vec2, "Hatch angle (degrees) and spacing (paper mm). Absent: a solid fill."),
                opt("holes", Ty::Arr(&Ty::Arr(&Ty::Vec2)), "Islands left out of the polygon, mm. Default: none."),
            ], "A hatched or filled polygon."),
            fields("Line", &[
                req("a", Ty::Vec2, "One end, mm."),
                req("b", Ty::Vec2, "The other end, mm."),
            ], "A line."),
            fields("Circle", &[
                req("center", Ty::Vec2, "Centre, mm."),
                req("radius", Ty::Num, "Radius, mm."),
            ], "A circle."),
            fields("Arc", &[
                req("center", Ty::Vec2, "Centre, mm."),
                req("radius", Ty::Num, "Radius, mm."),
                req("start", Ty::Num, "Start angle, radians."),
                req("end", Ty::Num, "End angle, radians; the arc runs counter-clockwise from the start."),
            ], "An arc."),
        ]),
    },
    TypeDef {
        name: "Target",
        doc: "What an annotation points at.",
        shape: Shape::Choice(&[
            fields("Edge", &[
                req("edge", Ty::Obj("GeomRef"), "The edge."),
                req("near", Ty::Vec2, "The point of the edge it points at, view plane."),
            ], "An edge of the view (only in a view)."),
            value("Point", Ty::Vec2, "A fixed point of the owner's plane, mm."),
        ]),
    },
    TypeDef {
        name: "TextFrame",
        doc: "The frame round a text.",
        shape: Shape::Choice(&[
            unit("None", "No frame."),
            unit("Rectangle", "A box."),
            unit("Rounded", "A box with round ends."),
            unit("Circle", "A circle."),
            unit("Flag", "A box with a pointed right end."),
        ]),
    },
    TypeDef {
        name: "WeldKind",
        doc: "The basic weld symbol (ISO 2553).",
        shape: Shape::Choice(&[
            unit("Fillet", "Fillet weld."),
            unit("SquareButt", "Square butt weld."),
            unit("VButt", "Single V butt weld."),
            unit("BevelButt", "Single bevel butt weld."),
            unit("Spot", "Spot weld."),
        ]),
    },
    TypeDef {
        name: "WeldSide",
        doc: "Which side of the joint is welded.",
        shape: Shape::Choice(&[
            unit("Arrow", "The arrow side: the symbol on the reference line."),
            unit("Other", "The other side: the symbol on the dashed line."),
            unit("Both", "Both sides."),
        ]),
    },
    TypeDef {
        name: "WeldFinish",
        doc: "The shape of a weld's face.",
        shape: Shape::Choice(&[
            unit("None", "Not given."),
            unit("Flush", "Flat."),
            unit("Convex", "Convex."),
            unit("Concave", "Concave."),
        ]),
    },
    TypeDef {
        name: "Process",
        doc: "ISO 1302: whether material is to be removed.",
        shape: Shape::Choice(&[
            unit("Any", "Any process."),
            unit("Removal", "Material shall be removed."),
            unit("NoRemoval", "Material shall not be removed."),
        ]),
    },
    TypeDef {
        name: "BalloonPart",
        doc: "A further number of a balloon.",
        shape: Shape::Object(&[
            req("text", Ty::Str, "The number."),
            opt("part", Ty::Str, "As the balloon's own."),
        ]),
    },
    TypeDef {
        name: "CellsLook",
        doc: "How a table of typed texts looks.",
        shape: Shape::Object(&[
            opt("widths", Ty::Arr(&Ty::Num), "The widths of the columns, mm; 0: as wide as the texts need. Default: all so."),
            opt("align", Ty::Arr(&Ty::Obj("ColumnAlign")), "How the texts of each column stand. Default: `Left`."),
            opt("formulas", Ty::Bool, "A cell that begins with `=` is worked out from others (`=B1*2.5`, `=SUM(B1:B4)`; + - * /, brackets, SUM, COUNT, MIN, MAX). Default: false, it is a text."),
        ]),
    },
    TypeDef {
        name: "ColumnAlign",
        doc: "How the texts of a column stand.",
        shape: Shape::Choice(&[
            unit("Left", "At the left."),
            unit("Center", "In the middle."),
            unit("Right", "At the right."),
        ]),
    },
    TypeDef {
        name: "Table",
        doc: "A table of a sheet.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id, from the drawing's `next_id` counter, never reused."),
            req("content", Ty::Obj("TableContent"), "What it holds."),
            f("at", Ty::Vec2, true, "mm", "The upper left corner of a table of cells, the lower left corner of a bill of material (it grows upwards from its header), sheet mm."),
        ]),
    },
    TypeDef {
        name: "TableContent",
        doc: "What a table holds.",
        shape: Shape::Choice(&[
            fields("Cells", &[
                req("rows", Ty::Arr(&Ty::Arr(&Ty::Str)), "The texts, row by row."),
                opt("header", Ty::Bool, "The first row is a header. Default: false."),
                opt("file", Ty::Str, "Where the CSV or tab separated file is the rows were read from and follow. A reader without the file keeps the rows. Absent: they follow none."),
                opt("look", Ty::Obj("CellsLook"), "Its columns and formulas. Default: as `CellsLook` with no member."),
            ], "Typed texts, or those of a file."),
            fields("Bom", &[
                req("view", Ty::Uint, "The `id` of the view of the product."),
                req("rows", Ty::Arr(&Ty::Obj("BomRow")), "The rows as last taken from the product, in its order. The Number column shows the number of a row; in a list where none has one, its place, from 1 (`2.1` below the second); `-` for one without beside others that have one."),
                opt("recap", Ty::Arr(&Ty::Obj("BomRow")), "The recapitulation as last taken: every part document at every level of the product with its total quantity; drawn as a second table (Part Number, Total Quantity, Type) 5 mm above the bill. Absent: not shown."),
                opt("columns", Ty::Arr(&Ty::Str), "Titles of columns added after the standard ones. Default: none."),
                opt("cells", Ty::Map(&Ty::Arr(&Ty::Str)), "The added columns' texts by part number, so they stay with their part when the rows change. Default: none."),
                opt("look", Ty::Obj("BomLook"), "Its columns, levels, order and pieces. Default: the columns Number, Part Number, Quantity and Type, the first level, in one piece that grows upwards."),
            ], "A bill of material: the columns Number, Part Number, Quantity and Type, then the added ones."),
            fields("Holes", &[
                req("view", Ty::Uint, "The `id` of the view whose holes it lists."),
                req("origin", Ty::Vec2, "Where the positions are measured from, the view's plane, mm."),
                req("rows", Ty::Arr(&Ty::Obj("HoleRow")), "The holes as last found."),
                opt("look", Ty::Obj("HoleTableLook"), "What it lists of them. Default: as `HoleTableLook` with no member."),
            ], "A hole table: the columns Hole, X, Y and Diameter; each label is also written beside its hole in the view. `at` is its upper left corner."),
            fields("Points", &[
                req("view", Ty::Uint, "The `id` of the view the points are in."),
                req("origin", Ty::Vec2, "Where the positions are measured from, the view's plane, mm."),
                req("rows", Ty::Arr(&Ty::Obj("PointRow")), "The points, in the order they were picked."),
            ], "A point table: the columns Point, X and Y; each label is also written beside its point in the view. `at` is its upper left corner."),
            fields("Bends", &[
                req("view", Ty::Uint, "The `id` of the unfolded view."),
                req("rows", Ty::Arr(&Ty::Obj("BendRow")), "Its bends as last found."),
            ], "A table of bends: the columns Bend, Direction, Angle, Inner radius and Length; each number is also written at its bend line. `at` is its upper left corner."),
        ]),
    },
    TypeDef {
        name: "BendRow",
        doc: "A bend line of an unfolded view.",
        shape: Shape::Object(&[
            f("at", Ty::Vec2, true, "mm", "Where its number stands, the view's plane."),
            f("length", Ty::Num, true, "mm", "The length of the line."),
            req("note", Ty::Obj("BendNote"), "What is bent there."),
        ]),
    },
    TypeDef {
        name: "PointRow",
        doc: "A vertex of a view in a point table.",
        shape: Shape::Object(&[
            req("label", Ty::Str, "`P1`, `P2`, ..."),
            req("point", Ty::Obj("GeomRef"), "The vertex."),
            opt("lost", Ty::Bool, "It was not found when the view was last projected: listed where it last was. Default: false."),
        ]),
    },
    TypeDef {
        name: "HoleRow",
        doc: "A hole seen end on.",
        shape: Shape::Object(&[
            req("label", Ty::Str, "`A1`, `A2`, `B1`: a letter per diameter, a number per hole."),
            req("center", Ty::Vec2, "Its centre in the view's plane, mm."),
            req("diameter", Ty::Num, "Its diameter, mm (the smallest of concentric circles)."),
            opt("hole", Ty::Obj("HoleData"), "Its data, in a table that lists them."),
        ]),
    },
    TypeDef {
        name: "HoleTableLook",
        doc: "What a hole table lists.",
        shape: Shape::Object(&[
            opt("details", Ty::Bool, "Depth, thread, fit and head of each hole too. Default: false."),
            opt("by_kind", Ty::Bool, "One row for all holes alike, with their number instead of a place. Default: false."),
        ]),
    },
    TypeDef {
        name: "HoleData",
        doc: "A hole as the part has it.",
        shape: Shape::Object(&[
            opt("feature", Ty::Str, "The feature that makes it (`Hole.1`; in a product after the name of its part, `Plate\\Hole.1`). Absent: none, and the size was measured in the view."),
            f("diameter", Ty::Num, true, "mm", "The hole itself, the core of a thread."),
            opt("tolerance", Ty::Obj("DimTolerance"), "Of the diameter. Default: `None`."),
            f("depth", Ty::Num, false, "mm", "How deep. Absent: through, or not known."),
            opt("through", Ty::Bool, "It goes through the part. Default: false."),
            opt("thread", Ty::Obj("HoleThread"), "Absent: none."),
            opt("head", Ty::Obj("HoleHead"), "Its wider top. Absent: none."),
            req("count", Ty::Uint, "How many the feature and its copies make."),
        ]),
    },
    TypeDef {
        name: "HoleThread",
        doc: "The thread of a hole.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "`M8`, `M10x1`, `1/4-20 UNC`."),
            opt("left", Ty::Bool, "Left-handed. Default: false."),
            f("depth", Ty::Num, false, "mm", "Absent: as far as the hole goes."),
        ]),
    },
    TypeDef {
        name: "HoleHead",
        doc: "The wider top of a hole; lengths in mm, angles in degrees.",
        shape: Shape::Choice(&[
            fields("Bore", &[
                req("diameter", Ty::Num, "Its diameter."),
                req("depth", Ty::Num, "Its depth."),
            ], "Counterbored."),
            fields("Sink", &[
                req("diameter", Ty::Num, "Its diameter at the top."),
                req("angle", Ty::Num, "Of the cone."),
            ], "Countersunk."),
            fields("Drill", &[
                req("diameter", Ty::Num, "Its diameter."),
                req("depth", Ty::Num, "Its depth."),
                req("angle", Ty::Num, "Of the cone below it."),
            ], "Counterdrilled."),
        ]),
    },
    TypeDef {
        name: "HoleNoteLook",
        doc: "What a hole note writes.",
        shape: Shape::Object(&[
            opt("left_out", Ty::Arr(&Ty::Obj("HoleNotePart")), "What it does not say. Default: it says all."),
            opt("through", Ty::Bool, "`THRU` after a hole that goes through. Default: false."),
            opt("head_first", Ty::Bool, "The line of the wider top comes first. Default: false."),
            opt("class", Ty::Str, "The class of the thread (`6H`). Default: none."),
            opt("after", Ty::Str, "A line at the end. Default: none."),
        ]),
    },
    TypeDef {
        name: "HoleNotePart",
        doc: "A part of a hole note.",
        shape: Shape::Choice(&[
            unit("Count", "How many there are."),
            unit("Tolerance", "The tolerance of the diameter."),
            unit("Depth", "The depths of hole and thread."),
            unit("Core", "The hole a thread is cut in."),
            unit("Head", "The wider top."),
        ]),
    },
    TypeDef {
        name: "BomRow",
        doc: "A part or product the product holds, with how many of it are beside each other.",
        shape: Shape::Object(&[
            req("part_number", Ty::Str, "Its part number."),
            req("quantity", Ty::Uint, "How many instances of it."),
            opt("product", Ty::Bool, "It is a product (an assembly). Default: false."),
            opt("key", Ty::Str, "What tells it from the other rows: the `id` of the document, or `#` and the name of a component of the product's own. Absent in older files."),
            opt("number", Ty::Str, "The number the product holds for it. Absent: none."),
            opt("level", Ty::Uint, "How many sub-products it is in. Default: 0, just below the product."),
            opt("texts", Ty::Map(&Ty::Str), "What a column can say of it, by name: `Description`, `Nomenclature`, `Revision`, `Material`, `Mass`, `Total Mass` and the properties of the document. Default: none."),
        ]),
    },
    TypeDef {
        name: "BomColumn",
        doc: "A column of a bill of material.",
        shape: Shape::Object(&[
            req("source", Ty::Str, "What it shows: `Number`, `Part Number`, `Quantity`, `Type`, or a name of `texts` of the rows."),
            opt("title", Ty::Str, "What stands above it. Absent: the name of what it shows."),
            f("width", Ty::Num, false, "mm", "Absent: as its texts need."),
        ]),
    },
    TypeDef {
        name: "BomOrder",
        doc: "The order of the rows of a bill of material.",
        shape: Shape::Choice(&[
            unit("Tree", "As the parts come in the product."),
            unit("Number", "By number, digits by their value; those without one last."),
            unit("PartNumber", "By part number, digits by their value."),
        ]),
    },
    TypeDef {
        name: "BomLook",
        doc: "How a bill of material is shown.",
        shape: Shape::Object(&[
            opt("columns", Ty::Arr(&Ty::Obj("BomColumn")), "The columns, from the left; those added in the table come after them. Default: Number, Part Number, Quantity and Type."),
            opt("levels", Ty::Bool, "The rows of all levels, those of a sub-product after its own. Default: false."),
            opt("order", Ty::Obj("BomOrder"), "The order of the rows of one level. Default: `Tree`."),
            opt("split", Ty::Uint, "So many rows at most, then the table goes on beside itself with its header again. Default: 0, any number."),
            opt("down", Ty::Bool, "The header on top and the rows below it; `at` is then the upper left corner. Default: false."),
        ]),
    },
    TypeDef {
        name: "Paper",
        doc: "A paper format (landscape size): ISO 216, and ASME Y14.1.",
        shape: Shape::Choice(&[
            unit("A0", "1189 x 841 mm."),
            unit("A1", "841 x 594 mm."),
            unit("A2", "594 x 420 mm."),
            unit("A3", "420 x 297 mm."),
            unit("A4", "297 x 210 mm."),
            unit("AnsiA", "279.4 x 215.9 mm (11 x 8.5 in)."),
            unit("AnsiB", "431.8 x 279.4 mm."),
            unit("AnsiC", "558.8 x 431.8 mm."),
            unit("AnsiD", "863.6 x 558.8 mm."),
            unit("AnsiE", "1117.6 x 863.6 mm (44 x 34 in)."),
        ]),
    },
    TypeDef {
        name: "Orientation",
        doc: "How the paper lies.",
        shape: Shape::Choice(&[
            unit("Landscape", "The long side horizontal."),
            unit("Portrait", "The long side vertical."),
        ]),
    },
    TypeDef {
        name: "Projection",
        doc: "The projection method.",
        shape: Shape::Choice(&[
            unit("FirstAngle", "A projection view goes on the side its eye looks towards: the view from the left on the right of its parent (ISO)."),
            unit("ThirdAngle", "A projection view goes on the side of its eye."),
        ]),
    },
    TypeDef {
        name: "View",
        doc: "A view on a sheet: a projection of its source document through its frame, scaled and placed.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id, from the drawing's `next_id` counter, never reused."),
            req("name", Ty::Str, "Its name in the tree and in its label (`Front view`, `Section view A-A`)."),
            req("kind", Ty::Obj("ViewKind"), "What it is and what it was made from."),
            opt("source", Ty::Str, "The `id` of the document it shows (one of the drawing's `documents`); a view made from a parent shows the parent's. Absent: a view of nothing."),
            req("frame", Ty::Obj("Frame"), "Where it looks from, in the source document's coordinates."),
            req("scale", Ty::Num, "Paper mm per model mm, greater than 0."),
            f("position", Ty::Vec2, true, "mm", "Where the frame's origin is on the sheet, from the lower left corner of the paper."),
            opt("ident", Ty::Str, "The callout letter of a section, detail or auxiliary view (`A`). Default: none."),
            opt("hidden_lines", Ty::Bool, "Hidden edges are drawn (dashed). Default: false."),
            opt("axes", Ty::Bool, "Axis lines of cylinders and cones seen side-on are drawn. Default: false."),
            opt("center_marks", Ty::Bool, "Centre marks of circles seen face-on are drawn. Default: false."),
            opt("threads", Ty::Bool, "Cosmetic threads are drawn (thin, ISO 6410). Default: false."),
            opt("look", Ty::Obj("ViewLook"), "What else it shows. Default: as `ViewLook` with no member."),
            opt("shape", Ty::Obj("ViewShape"), "What part of its model it shows. Default: all of it, unbroken."),
            opt("cache", Ty::Obj("ViewCache"), "What was last projected. Default: nothing projected yet."),
            opt("dimensions", Ty::Arr(&Ty::Obj("Dimension")), "Its dimensions. Default: none."),
            opt("gdt", Ty::Arr(&Ty::Obj("GdtNote")), "Its geometrical tolerances and datum features. Default: none."),
            opt("annotations", Ty::Arr(&Ty::Obj("Annotation")), "Its texts, balloons, symbols and 2D geometry, view plane. Default: none."),
        ]),
    },
    TypeDef {
        name: "ViewShape",
        doc: "What part of its model a view shows. Breaks and the limit change only how it is drawn: the cache keeps the whole projection and dimensions the true lengths.",
        shape: Shape::Object(&[
            opt("breaks", Ty::Arr(&Ty::Obj("ViewBreak")), "The stretches taken out; what lies beyond moves towards the view's origin. Default: none."),
            opt("turn", Ty::Num, "Degrees by which the axes the breaks are along are turned from those of the view plane, about its origin. Default: 0."),
            opt("gap", Ty::Num, "Paper mm left between the sides of a break. Absent: 4."),
            opt("line", Ty::Obj("BreakLine"), "How the sides of a break and the edge of an outline are drawn. Default: `Zigzag`."),
            opt("limit", Ty::Obj("Limit"), "The region it is limited to. Absent: none."),
            opt("openings", Ty::Arr(&Ty::Obj("Opening")), "The outlines inside which the material in front is taken away. Default: none."),
        ]),
    },
    TypeDef {
        name: "ViewBreak",
        doc: "A stretch taken out of a view.",
        shape: Shape::Object(&[
            opt("axis", Ty::Obj("BreakAxis"), "Along which axis of the view plane. Default: `X`."),
            req("from", Ty::Num, "Where it begins, view plane, model mm."),
            req("to", Ty::Num, "Where it ends."),
        ]),
    },
    TypeDef {
        name: "BreakAxis",
        doc: "An axis of the view plane.",
        shape: Shape::Choice(&[
            unit("X", "The view gets narrower."),
            unit("Y", "The view gets lower."),
        ]),
    },
    TypeDef {
        name: "BreakLine",
        doc: "A break line (ISO 128): thin.",
        shape: Shape::Choice(&[
            unit("Zigzag", "Straight with zigzags."),
            unit("Wavy", "As drawn by hand."),
            unit("Straight", "Straight."),
            unit("None", "Not drawn."),
        ]),
    },
    TypeDef {
        name: "Limit",
        doc: "What a view is limited to.",
        shape: Shape::Object(&[
            req("region", Ty::Obj("Region"), "The region shown."),
            opt("no_edge", Ty::Bool, "Its edge is not drawn. Default: false."),
        ]),
    },
    TypeDef {
        name: "Opening",
        doc: "A broken-out section in a view.",
        shape: Shape::Object(&[
            req("region", Ty::Obj("Region"), "Its outline."),
            f("depth", Ty::Num, false, "mm", "How far behind the front of the part it is cut. Absent: through the axis of the hole, else of the round body, under the outline."),
        ]),
    },
    TypeDef {
        name: "Region",
        doc: "A region of the view plane, model mm.",
        shape: Shape::Choice(&[
            fields("Half", &[
                req("keep", Ty::Obj("Side"), "The side of the line that belongs to it."),
                req("at", Ty::Num, "Where the line is: its x for the left and right halves, its y for the others."),
            ], "One side of a line."),
            fields("Circle", &[
                req("center", Ty::Vec2, "Its centre."),
                req("radius", Ty::Num, "Its radius, greater than 0."),
            ], "A circle."),
            fields("Outline", &[
                req("points", Ty::Arr(&Ty::Vec2), "Its corners, three or more; the last joins the first."),
            ], "A closed outline."),
        ]),
    },
    TypeDef {
        name: "Side",
        doc: "A side of a line.",
        shape: Shape::Choice(&[
            unit("Left", "Left of it."),
            unit("Right", "Right of it."),
            unit("Top", "Above it."),
            unit("Bottom", "Below it."),
        ]),
    },
    TypeDef {
        name: "CutPin",
        doc: "A hole centre a cut line goes through and follows.",
        shape: Shape::Object(&[
            req("on", Ty::Uint, "The point of the cut line that lies on it (0 `from`, 1 `to`, then `steps`), or with `leg` the cut that runs through it (0 the first)."),
            opt("leg", Ty::Bool, "`on` counts cuts, not points. Default: false."),
            req("at", Ty::Obj("GeomRef"), "The circle or arc of the parent."),
        ]),
    },
    TypeDef {
        name: "ViewLook",
        doc: "What a view shows beyond its kind.",
        shape: Shape::Object(&[
            opt("tangent", Ty::Obj("TangentEdges"), "How the edges between tangent faces are drawn. Default: `Shown`."),
            opt("no_label", Ty::Bool, "No name and scale below it. Default: false."),
            opt("free", Ty::Bool, "It moves freely, not in line with its parent. Default: false."),
            opt("hatch", Ty::Obj("HatchLook"), "The hatching of a section. Default: as `HatchLook` with no member."),
            opt("cut_only", Ty::Bool, "Section: the cut faces alone, nothing behind them. Default: false."),
            f("depth", Ty::Num, false, "mm", "Section: nothing further than this behind the plane is shown, model mm, greater than 0. Absent: everything."),
            opt("uncut", Ty::Arr(&Ty::Str), "Section: the part numbers of the components left whole. Default: none."),
            opt("unfolded", Ty::Bool, "The flat pattern of the part's sheet metal is shown, with its bend lines. Default: false."),
            opt("ribs_whole", Ty::Bool, "Section: ribs and stiffeners the plane runs along are not hatched. Default: false."),
            opt("scene", Ty::Str, "The name of the named view of the product whose places its components have in this view. Absent: as the product stands."),
            opt("second", Ty::Str, "The named view whose places are drawn thin with two dots besides, of the components that stand elsewhere in it. Absent: none."),
            opt("parts", Ty::Arr(&Ty::Obj("PartRule")), "Parts of the product drawn otherwise; the last rule for a part counts. Default: none."),
            opt("edges", Ty::Arr(&Ty::Obj("EdgeRule")), "Edges drawn otherwise. Default: none."),
            opt("corner", Ty::Obj("CornerCut"), "A quarter or half cut away in a picture. Absent: nothing."),
        ]),
    },
    TypeDef {
        name: "PartRule",
        doc: "How a part of a product is drawn in a view.",
        shape: Shape::Object(&[
            req("part", Ty::Str, "Its part number."),
            req("show", Ty::Obj("PartShow"), "How."),
        ]),
    },
    TypeDef {
        name: "PartShow",
        doc: "How a part is drawn.",
        shape: Shape::Choice(&[
            unit("Whole", "As any other."),
            unit("Off", "Not at all; it hides nothing either."),
            unit("Thin", "With the thin pen."),
            unit("Phantom", "As a neighbour: thin with two dots, and never cut."),
        ]),
    },
    TypeDef {
        name: "EdgeRule",
        doc: "An edge drawn otherwise.",
        shape: Shape::Object(&[
            req("at", Ty::Obj("GeomRef"), "The edge; it is followed as that of a dimension."),
            req("pen", Ty::Obj("EdgePen"), "Its line."),
        ]),
    },
    TypeDef {
        name: "EdgePen",
        doc: "The line of an edge.",
        shape: Shape::Choice(&[
            unit("Own", "As every edge of its kind."),
            unit("Off", "Not drawn."),
            unit("Thin", "Thin."),
            unit("Dashed", "Thin and dashed."),
            unit("Phantom", "Thin, a long dash and two dots."),
        ]),
    },
    TypeDef {
        name: "CornerCut",
        doc: "What is cut away towards the eye in a picture.",
        shape: Shape::Object(&[
            f("at", Ty::Vec3, true, "mm", "The point it is cut down to, in the space of the document."),
            opt("away", Ty::Obj("CutAway"), "What goes. Default: `Quarter`."),
        ]),
    },
    TypeDef {
        name: "CutAway",
        doc: "What is cut away.",
        shape: Shape::Choice(&[
            unit("Quarter", "All that is nearer to the eye along both the X and the Y axis of the document."),
            unit("HalfX", "All that is nearer along its X axis."),
            unit("HalfY", "All that is nearer along its Y axis."),
        ]),
    },
    TypeDef {
        name: "TangentEdges",
        doc: "How the edges between tangent faces are drawn.",
        shape: Shape::Choice(&[
            unit("Shown", "As any other edge."),
            unit("Thin", "With the thin pen."),
            unit("Hidden", "Not at all."),
        ]),
    },
    TypeDef {
        name: "HatchLook",
        doc: "The hatching of a section's cut faces.",
        shape: Shape::Object(&[
            opt("angle", Ty::Num, "Degrees from the sheet's x. Default: 45."),
            opt("spacing", Ty::Num, "Paper mm between the lines, greater than 0. Default: 2.5."),
            opt("per_part", Ty::Bool, "Every part of a product has its own angle and spacing, by its row in the bill of material, or by what it touches where the cache says so (`hatch_looks`). Default: false."),
            opt("thin_black", Ty::Bool, "A cut face less than 1 mm wide on average on paper is filled. Default: false."),
        ]),
    },
    TypeDef {
        name: "ViewKind",
        doc: "The kind of a view. A parent is the `id` of another view of the drawing.",
        shape: Shape::Choice(&[
            unit("Front", "The first view: on a plane or planar face of the source."),
            fields("Projection", &[
                req("parent", Ty::Uint, "The view it is projected from."),
                req("direction", Ty::Obj("Direction"), "Which side of the parent it looks from."),
            ], "Projected from a parent, aligned with it."),
            fields("Isometric", &[
                opt("parent", Ty::Uint, "The view whose axes it starts from. Absent: the model's front (X to the right, Z up)."),
            ], "An isometric view: from the front, right and top of its parent."),
            fields("Auxiliary", &[
                req("parent", Ty::Uint, "The view it looks at."),
                req("angle", Ty::Num, "The direction of the line it looks across, degrees from the parent's x axis."),
                opt("flip", Ty::Bool, "Looks from the right of the line instead of its left. Default: false."),
                opt("edge", Ty::Obj("GeomRef"), "The line of the parent it is square to: `angle` follows it. Absent: none."),
            ], "Looks at the parent perpendicular to a line in it, folded out about that line."),
            fields("Section", &[
                req("parent", Ty::Uint, "The view the cut line is drawn in."),
                f("from", Ty::Vec2, true, "mm", "The cut line's first point, in the parent's view plane (model mm)."),
                f("to", Ty::Vec2, true, "mm", "Its second point."),
                opt("flip", Ty::Bool, "Looks from the right of the line instead of its left. Default: false."),
                opt("steps", Ty::Arr(&Ty::Vec2), "The ends of further cuts parallel to the first, in the parent's view plane: each goes through its end and starts where the one before ends. Default: none."),
                opt("aligned", Ty::Bool, "The further cuts go on from end to end in any direction, each shown turned into the plane of the first. Default: false."),
                opt("pins", Ty::Arr(&Ty::Obj("CutPin")), "The hole centres the cut line goes through and follows. Default: none."),
            ], "A section of the source by the plane through the cut line and the parent's line of sight; the cut faces are hatched."),
            fields("Detail", &[
                req("parent", Ty::Uint, "The view the circle is drawn in."),
                f("center", Ty::Vec2, true, "mm", "The circle's centre, in the parent's view plane (model mm)."),
                f("radius", Ty::Num, true, "mm", "Its radius, greater than 0."),
                opt("half", Ty::Vec2, "Half the width and height of a rectangle about the centre that takes the place of the circle, mm. Absent: the circle."),
                opt("outline", Ty::Arr(&Ty::Vec2), "The corners of a closed outline that takes the place of both, `center` being the middle of its box. Default: none."),
                opt("pin", Ty::Obj("GeomRef"), "The circle or arc of the parent its centre follows. Absent: none."),
            ], "The part of the parent inside a circle, at the view's own scale."),
        ]),
    },
    TypeDef {
        name: "Direction",
        doc: "The side a projection view looks from, seen from its parent.",
        shape: Shape::Choice(&[
            unit("Left", "From the parent's left."),
            unit("Right", "From its right."),
            unit("Top", "From above."),
            unit("Bottom", "From below."),
            unit("Rear", "From behind."),
        ]),
    },
    TypeDef {
        name: "Frame",
        doc: "A view frame: the eye looks along `-(x × y)`; a point `p` of the source is at `((p - origin)·x, (p - origin)·y)` in the view plane.",
        shape: Shape::Object(&[
            f("origin", Ty::Vec3, true, "mm", "The point of the source at the origin of the view plane."),
            req("x", Ty::Vec3, "The view plane's x axis (to the right on paper): a unit vector."),
            req("y", Ty::Vec3, "Its y axis (up on paper): a unit vector square to `x`."),
        ]),
    },
    TypeDef {
        name: "ViewCache",
        doc: "What a view last projected, in its view plane (model mm). A reader shows it as it is; it projects again when the source's fingerprint changed.",
        shape: Shape::Object(&[
            opt("fingerprint", Ty::Str, "The fingerprint of the source the cache was made from: 64-bit FNV-1a of the source's features, parameters and product structure, 16 hex digits. Absent: never projected."),
            opt("edges", Ty::Arr(&Ty::Obj("CachedEdge")), "The projected edges. Default: none."),
            opt("hatch", Ty::Arr(&Ty::Arr(&Ty::Arr(&Ty::Vec2))), "The cut faces of a section, each as loops (outer first, then holes) of points. Default: none."),
            opt("hatch_parts", Ty::Arr(&Ty::Uint), "The part each of `hatch` is cut from: its row, from 0, in the source's bill of material, or the solid's place. Absent: one part."),
            opt("hatch_looks", Ty::Arr(&Ty::Uint), "Which hatching each of `hatch` has when every part has its own: 0 as given, 1 turned by 90 degrees, 2 and 3 the same at 0.6 of the spacing, 4 and 5 at 1.6, 6 and 7 at 0.4, 8 and 9 at 2.5. Absent: by its row."),
            opt("hatch_tilts", Ty::Arr(&Ty::Num), "The direction that takes the place of 45 degrees for each of `hatch`, where a picture is cut. Absent: 45."),
            opt("marks", Ty::Arr(&Ty::Obj("CachedMark")), "Axis lines and centre marks, when the view asks for them. Default: none."),
            opt("borders", Ty::Arr(&Ty::Obj("CachedPrim")), "The break lines round what is cut open. Default: none."),
            opt("threads", Ty::Arr(&Ty::Obj("CachedEdge")), "The thin lines of cosmetic threads, when the view asks for them. Default: none."),
            opt("moved", Ty::Arr(&Ty::Obj("CachedMove")), "How each solid of the source is moved in the scene the view shows, by its number. Default: none is."),
        ]),
    },
    TypeDef {
        name: "CachedMove",
        doc: "How a view shows a part elsewhere than it is.",
        shape: Shape::Object(&[
            req("shift", Ty::Vec2, "In the view plane, mm."),
            req("turned", Ty::Uint, "Parts turned alike have one number. 0: not turned."),
        ]),
    },
    TypeDef {
        name: "CachedMark",
        doc: "An axis line or a centre mark, drawn with the chain pen.",
        shape: Shape::Object(&[
            req("kind", Ty::Obj("MarkKind"), "What it is."),
            req("lines", Ty::Arr(&Ty::Obj("CachedPrim")), "Its lines: one for an axis, two for a centre mark."),
            req("center", Ty::Vec2, "The circle's centre, or the middle of the axis."),
            req("radius", Ty::Num, "The radius of the circle or of the face; of a bend line its inner radius."),
            opt("bend", Ty::Obj("BendNote"), "What is bent at a bend line. Absent: no bend line."),
        ]),
    },
    TypeDef {
        name: "MarkKind",
        doc: "What an axis mark is.",
        shape: Shape::Choice(&[
            unit("Axis", "The axis of a cylinder or cone seen side-on."),
            unit("Center", "The centre of a circle seen face-on."),
            unit("Bend", "The middle line of a bend, in a view of the flat pattern."),
        ]),
    },
    TypeDef {
        name: "BendNote",
        doc: "What is bent at a bend line of a flat pattern.",
        shape: Shape::Object(&[
            req("up", Ty::Bool, "Towards the eye."),
            f("angle", Ty::Num, true, "deg", "How far it is bent."),
            f("radius", Ty::Num, true, "mm", "The inner radius."),
        ]),
    },
    TypeDef {
        name: "CachedEdge",
        doc: "One projected edge or piece of one.",
        shape: Shape::Object(&[
            req("prim", Ty::Obj("CachedPrim"), "Its geometry."),
            opt("visible", Ty::Bool, "False for a hidden piece (drawn dashed). Default: true."),
            opt("kind", Ty::Obj("EdgeKind"), "What it comes from. Default: `Sharp`."),
            opt("source", Ty::Arr(&Ty::Uint), "The solid (index among the source's solids) and the B-rep edge it is the projection of, what dimensions refer to. Absent for silhouettes."),
            opt("pen", Ty::Obj("EdgePen"), "The line it is drawn with. Default: `Own`."),
        ]),
    },
    TypeDef {
        name: "CachedPrim",
        doc: "A projected curve.",
        shape: Shape::Choice(&[
            fields("Line", &[
                req("a", Ty::Vec2, "Start."),
                req("b", Ty::Vec2, "End."),
            ], "A segment."),
            fields("Arc", &[
                req("center", Ty::Vec2, "Centre."),
                req("radius", Ty::Num, "Radius."),
                req("start", Ty::Num, "Start angle, radians from +x."),
                req("end", Ty::Num, "End angle; the arc runs counter-clockwise from `start`."),
            ], "A circular arc."),
            fields("Circle", &[
                req("center", Ty::Vec2, "Centre."),
                req("radius", Ty::Num, "Radius."),
            ], "A full circle."),
            fields("Polyline", &[
                req("points", Ty::Arr(&Ty::Vec2), "Its points."),
                opt("closed", Ty::Bool, "The last point joins the first. Default: false."),
            ], "A chain of points (free-form curves, ellipses)."),
        ]),
    },
    TypeDef {
        name: "EdgeKind",
        doc: "What a projected edge comes from.",
        shape: Shape::Choice(&[
            unit("Sharp", "An edge between faces that meet at an angle."),
            unit("Smooth", "An edge between tangent faces."),
            unit("Silhouette", "The outline of a curved face."),
        ]),
    },
];

/// The JSON Schema (draft 2020-12) of the drawing files this version
/// writes.
pub fn schema() -> Value {
    crate::format::schema_for(
        TYPES,
        FORMAT_NAME,
        FORMAT_VERSION,
        &format!("OpenKangal drawing file (.kdraw), format version {FORMAT_VERSION}"),
    )
}

/// The schema as committed.
pub fn schema_text() -> String {
    crate::format::pretty(&schema())
}

/// The field reference of the specification.
pub fn reference_markdown() -> String {
    crate::format::reference_markdown_for(TYPES)
}

#[cfg(test)]
#[path = "drawing_format_tests.rs"]
mod tests;
