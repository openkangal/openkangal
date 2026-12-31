// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: The first wireframe features and the operations on curves and surfaces
//! (docs/design/wireframe.md).

use super::super::{f, opt, req, unit, value, Shape, Ty, TypeDef};
use super::UINT;

pub(super) const WIREFRAME: &[TypeDef] = &[
    TypeDef {
        name: "Extract",
        doc: "An extract: the faces, edges or vertices it names, copied at every update from the result that holds them (a body's solid, or another extract's result) into a body of its own: faces make a sheet (the faces in the order given, with the edges they share), edges a wire, vertices a point body. All elements are of one kind and lie in one result. Its faces are `Extracted` (element: 1 + the index of the element the face copies); a wire's edges and a point body's vertices carry the same name, and edges and vertices are named by the faces, curves or points around them as usual. The feature lies in a geometrical set.",
        shape: Shape::Object(&[
            req("elements", Ty::Arr(&Ty::Obj("Reference")), "The elements: `Sub` references (faces, edges or vertices by topological name), all of one kind and of one result."),
            opt("propagation", Ty::Obj("WireframePropagation"), "What else is copied at every update: `Point` (edges or faces connected to the elements), `Tangent` (those continuing them tangentially, within `angle`). Absent: `None`, the elements only."),
            opt("complement", Ty::Bool, "Everything of the result but those elements, of their kind. Default `false`."),
            f("angle", Ty::Num, false, "rad", "`Tangent`: edges or faces turning by at most this continue each other; at most a quarter turn (parameter `TangencyAngle`). Absent: 0.5 degree."),
        ]),
    },
    TypeDef {
        name: "WireframePropagation",
        doc: "How far a Boundary or an Extract goes from what was picked.",
        shape: Shape::Choice(&[
            unit("None", "Only what was picked."),
            unit("Point", "On through connected elements (point continuity)."),
            unit("Tangent", "On while they continue tangentially (within 0.5 degree)."),
            unit("Complete", "The whole free boundary (Boundary only)."),
        ]),
    },
    TypeDef {
        name: "CircleMode",
        doc: "How a Circle is defined.",
        shape: Shape::Choice(&[
            unit("CenterRadius", "`center`, `support` and `radius`."),
            unit("CenterPoint", "`center`, `support` and the point in `points` the circle passes through."),
            unit("ThreePoints", "The three `points`; an arc runs from the first through the second to the third."),
            unit("TwoElements", "Touching the two `elements`, with `radius`."),
            unit("ThreeElements", "Touching the three `elements`."),
            unit("CenterElement", "About `center`, touching the one in `elements`."),
        ]),
    },
    TypeDef {
        name: "WireCircle",
        doc: "A circle or arc in space. Its result is a wire of one curve, element 1 (`Extracted`). The feature lies in a geometrical set.",
        shape: Shape::Object(&[
            req("mode", Ty::Obj("CircleMode"), "The circle type."),
            opt("center", Ty::Obj("Reference"), "The centre: a point (centre types)."),
            opt("support", Ty::Obj("Reference"), "The support: a plane or planar face; the circle lies parallel to it through the centre (centre types)."),
            opt("points", Ty::Arr(&Ty::Obj("Reference")), "The point it passes through (`CenterPoint`) or its three points (`ThreePoints`). Absent: none."),
            f("radius", Ty::Num, true, "mm", "The radius (`CenterRadius`; parameter `Radius`)."),
            req("whole", Ty::Bool, "A whole circle; otherwise an arc."),
            f("start", Ty::Num, true, "rad", "The arc's start angle in the support plane from its first axis (`CenterPoint`: from the point); parameter `StartAngle`."),
            f("end", Ty::Num, true, "rad", "The arc's end angle; parameter `EndAngle`."),
            opt("elements", Ty::Arr(&Ty::Obj("Reference")), "The curves the circle is tangent to and the points it goes through (the types with elements); an arc runs from the first to the last. Absent: none."),
            opt("solution", Ty::Int, "Which of the circles that touch the elements, from 0; counted round when there are fewer. Default 0."),
            opt("other_part", Ty::Bool, "An arc between two touching points: the rest of the circle instead. Default false."),
        ]),
    },
    TypeDef {
        name: "Polyline",
        doc: "A polyline through points in order, with an arc of `radius` tangent to both runs at every corner. Its result is a wire whose edges are elements 1, 2, ... in order. The feature lies in a geometrical set.",
        shape: Shape::Object(&[
            req("points", Ty::Arr(&Ty::Obj("Reference")), "The points, two or more."),
            f("radius", Ty::Num, true, "mm", "The corner radius; 0: sharp corners (parameter `Radius`)."),
            req("closed", Ty::Bool, "A run from the last point back to the first."),
            opt("corners", Ty::Arr(&Ty::Obj("CornerRadius")), "Corners with a radius of their own; the others take `radius`. Absent: none."),
        ]),
    },
    TypeDef {
        name: "CornerRadius",
        doc: "The radius at one corner of a polyline.",
        shape: Shape::Object(&[
            req("point", Ty::Int, "The corner's point: its index in `points`, from 0. A first or last point of an open polyline has no corner; an index past the points is ignored."),
            f("radius", Ty::Num, true, "mm", "The radius there; 0: a sharp corner."),
        ]),
    },
    TypeDef {
        name: "Intersection",
        doc: "The intersection of two elements: surfaces (a geometry feature's sheet or a body's skin, by `Plane` reference to the feature; a face; a plane) give curves trimmed to the faces, or points where they only touch; a curve (a wire, an edge, a line, a sketch) and a surface give points. Its result is a wire or a point body. The feature lies in a geometrical set.",
        shape: Shape::Object(&[
            req("first", Ty::Obj("Reference"), "The first element."),
            req("second", Ty::Obj("Reference"), "The second element."),
            opt("extend_first", Ty::Bool, "The first element is taken as endless: one straight line, or a surface carried on past its borders. Default false."),
            opt("extend_second", Ty::Bool, "The same for the second element. Default false."),
            opt("passing", Ty::Bool, "Two straight lines that pass each other without meeting give the middle of the shortest way between them. Default false."),
            opt("area", Ty::Bool, "Of a body (a `Plane` reference to it) and a surface, plane or planar face: the part of that one inside the body, a sheet, in place of its outline. Default false."),
        ]),
    },
    TypeDef {
        name: "Projection",
        doc: "Points or curves projected onto a support, normal to it or along a direction; onto a plane the image is exact, onto other faces a B-spline within 0.0001 mm. Its result is a wire or a point body. The feature lies in a geometrical set.",
        shape: Shape::Object(&[
            req("projected", Ty::Arr(&Ty::Obj("Reference")), "The points or curves (not both)."),
            req("support", Ty::Obj("Reference"), "The support: a surface, a face or a plane."),
            opt("direction", Ty::Obj("Reference"), "Along this direction (a line, an edge, a plane's normal, an axis). Absent: normal to the support."),
            opt("nearest", Ty::Bool, "Of several runs a curve gives only the one nearest it. Default false."),
            f("smooth", Ty::Num, false, "mm", "Corners of the projected curves are taken out within this; 0: they stay (parameter `Deviation`). Default 0."),
            opt("smooth_curvature", Ty::Bool, "With `smooth`: jumps of curvature are taken out too. Default false."),
        ]),
    },
    TypeDef {
        name: "Boundary",
        doc: "The free boundary of a sheet as a wire. The feature lies in a geometrical set.",
        shape: Shape::Object(&[
            req("from", Ty::Obj("Reference"), "The sheet (a `Plane` reference to the feature, or one of its faces: the complete boundary), or a free edge to start from."),
            req("propagation", Ty::Obj("WireframePropagation"), "From an edge: `None` (the edge), `Point` (the connected boundary), `Tangent` (while tangent), `Complete` (all of it)."),
            opt("limits", Ty::Arr(&Ty::Obj("Reference")), "Up to two points: only the part of the boundary between their feet on it (one point: up to it, on an open boundary). Absent: all of it."),
            opt("other_part", Ty::Bool, "The other part of the boundary. Default `false`."),
        ]),
    },
    TypeDef {
        name: "Join",
        doc: "A Join: sheets sewn along the boundary edges they share (edges meeting over part of their length are split first), or wires joined end to end, into one sheet or wire oriented like the first element. Its faces (a wire's edges) are those of the elements, copied by the Join with the element's place as copy number. The feature lies in a geometrical set and its elements are hidden when it is made.",
        shape: Shape::Object(&[
            req("elements", Ty::Arr(&Ty::Obj("Reference")), "The sheets or wires, `Plane` references to geometry features, in order."),
            req("connexity", Ty::Bool, "Refuse a result in several pieces (Check connexity)."),
            req("tangency", Ty::Bool, "Refuse sharp edges where the elements meet, beyond 0.5 degree (Check tangency)."),
            f("distance", Ty::Num, true, "mm", "The merging distance: elements closer than this are joined; above 0, at most 0.1 (parameter `MergingDistance`)."),
            opt("simplify", Ty::Bool, "Simplify the result: faces on one plane facing the same side that meet along an edge become one face, and straight edges end to end on one line become one edge; the merged face keeps the name of the first of its faces. Absent: false. Curves are not simplified."),
            opt("simplify_curved", Ty::Bool, "With `simplify`: curved faces on one surface become one too; closed round it, the last edge between them is its seam. Absent: true."),
            opt("left_out", Ty::Arr(&Ty::Obj("Reference")), "Faces of the surfaces (edges of the curves) among the elements that are left out of the result. Absent: none."),
            f("angle", Ty::Num, false, "rad", "What Check tangency still takes as tangent. Absent: 0.5 degree."),
        ]),
    },
    TypeDef {
        name: "Healing",
        doc: "A Healing: sheets whose free edges come within the merging distance of each other but not within the kernel tolerance are moved onto each other and sewn into one sheet oriented like the first element. Vertices closer than the distance meet at their mean, edges along each other become their mean curve, and a face that no longer holds its edges gets a new surface through them (a plane, or the surface of a Fill of its outline, with the edges of its holes laid onto it); an edge others run along only in part is cut at their corners; no face moves by more than the distance. Its faces are those of the elements, copied with the element's place as copy number, as a Join's are. The elements are hidden when it is made.",
        shape: Shape::Object(&[
            req("elements", Ty::Arr(&Ty::Obj("Reference")), "The sheets, `Plane` references to geometry features, in order."),
            f("distance", Ty::Num, true, "mm", "The merging distance: gaps up to this are closed; above 0, at most 0.1 (parameter `MergingDistance`)."),
            f("distance_objective", Ty::Num, false, "mm", "Gaps up to this are closed but not named in the report; the result is exact whatever it is (parameter `DistanceObjective`). Default 0."),
            opt("partial", Ty::Bool, "Gaps along part of an edge are closed wherever they are; false: only where the elements cannot be healed otherwise. Default true."),
            opt("continuity", Ty::Obj("HealContinuity"), "How far it goes. Default `Point`."),
            f("tangency_angle", Ty::Num, false, "rad", "`Tangent`: edges up to this angle are made tangent, sharper ones stay (parameter `TangencyAngle`). Default 0.5 degree."),
            f("tangency_objective", Ty::Num, false, "rad", "`Tangent`: edges under this angle count as tangent (parameter `TangencyObjective`). Default 0.05 degree."),
            opt("sharp", Ty::Arr(&Ty::Obj("Reference")), "Edges of the elements that stay sharp. Default empty."),
            opt("frozen", Ty::Arr(&Ty::Obj("Reference")), "Those of `elements` that keep shape and place; the others come to them. Default empty."),
            opt("clean", Ty::Bool, "Faces that lie on another one and slivers no wider than the merging distance are left out first. Default false."),
        ]),
    },
    TypeDef {
        name: "HealContinuity",
        doc: "How far a Healing goes.",
        shape: Shape::Choice(&[
            unit("Point", "The gaps are closed."),
            unit("Tangent", "Edges under the tangency angle are made tangent too: the untrimmed free-form faces beside them bend by up to 0.1 mm; planes, other exact faces, trimmed and frozen faces keep their shape."),
        ]),
    },
    TypeDef {
        name: "Invert",
        doc: "Invert Orientation: a sheet turned over, its faces copied by the feature, or a wire run the other way (its edges in the other order, each reversed, keeping its name). The feature lies in a geometrical set.",
        shape: Shape::Object(&[req("element", Ty::Obj("Reference"), "The sheet or wire, a `Plane` reference to a geometry feature, a sketch, a reference line.")]),
    },
    TypeDef {
        name: "Disassemble",
        doc: "One piece of a sheet or wire. The feature lies in a geometrical set.",
        shape: Shape::Object(&[
            req("element", Ty::Obj("Reference"), "The sheet or wire, a `Plane` reference to a geometry feature."),
            req("cells", Ty::Bool, "Every face or edge apart (All Cells); false: connected pieces (Domains Only)."),
            req("index", Ty::Uint, "Which piece, from 0, in the order of their first face or edge."),
        ]),
    },
    TypeDef {
        name: "Moved",
        doc: "A sheet or wire moved into a result of its own, its faces copied by the feature. The feature lies in a geometrical set.",
        shape: Shape::Object(&[
            req("element", Ty::Obj("Reference"), "The sheet or wire, a `Plane` reference to a geometry feature."),
            req("motion", Ty::Obj("Motion"), "How it moves."),
        ]),
    },
    TypeDef {
        name: "Motion",
        doc: "How a `Moved` feature moves its element: the data of a Part Design transformation.",
        shape: Shape::Choice(&[
            value("Translation", Ty::Obj("Translation"), "Translate."),
            value("Rotation", Ty::Obj("Rotation"), "Rotate."),
            value("Symmetry", Ty::Obj("Symmetry"), "Symmetry."),
            value("Scaling", Ty::Obj("Scaling"), "Scaling."),
        ]),
    },
    TypeDef {
        name: "SurfaceExtrude",
        doc: "A surface extrusion: the standard curves of a sketch, cut into chains open or closed (a point where three curves end is refused), each swept along the direction between two lengths into faces of one sheet; a closed chain gives a tube without caps. Faces are `Side` of the sketch element that swept them (pieces numbered when a whole circle swept obliquely gives two). The feature lies in a geometrical set.",
        shape: Shape::Object(&[
            opt("sketch", Ty::Uint, "Id of the sketch whose curves are swept. Absent with `curves`."),
            opt("curves", Ty::Arr(&Ty::Obj("Reference")), "Curves swept in place of a sketch's: edges, sketch elements, whole sketches, curves and boundaries; faces are then `Side` of the number of the curve (1, 2, ...). Without a direction they are swept square to the plane they lie in. Default empty."),
            f("first", Ty::Num, true, "mm", "Limit 1: the length along the direction (parameter `FirstLimit\\Length`)."),
            f("second", Ty::Num, true, "mm", "Limit 2: the length against the direction (parameter `SecondLimit\\Length`); `first + second` is greater than 0, either may be negative."),
            req("reversed", Ty::Bool, "Reverse Direction: the direction is turned round."),
            opt("mirrored", Ty::Bool, "Mirrored Extent: `first` on both sides, `second` unused. Default `false`."),
            opt("direction", Ty::Obj("Reference"), "The direction: a reference line, a sketch line, a straight edge, a plane or planar face (its normal), or an axis; not in the sketch plane. Absent: the sketch normal."),
            opt("up_to", Ty::Obj("Reference"), "Limit 1 ends at this plane, planar face or surface in place of its length. Absent: the length."),
            opt("up_to_second", Ty::Obj("Reference"), "Limit 2 likewise."),
        ]),
    },
    TypeDef {
        name: "Split",
        doc: "Split of Part Design: the solid of the body cut by `cutter`, the side its normal points to kept unless `other_side`. The faces that close the solid are the cutter's.",
        shape: Shape::Object(&[
            opt("cutter", Ty::Opt(&Ty::Obj("Reference")), "The cutting element: a plane (an origin plane or a reference plane, `Plane`), a planar face (`Sub`) or a whole surface (`Plane` of a geometry feature). `null` until one is picked."),
            req("other_side", Ty::Bool, "`true`: keep the side the cutter's normal points away from."),
            opt("more", Ty::Arr(&Ty::Obj("SplitTool")), "More cutting elements, each cutting what the others leave. Absent: none."),
            opt("all", Ty::Bool, "`true`: every piece is kept, each in a body of its own that begins with a `Piece`; the body of the split keeps the piece on the kept side of every cutting element. Absent: only that one is kept."),
            f("gap", Ty::Num, false, "mm", "With `all`: the width the cut takes away, half on each side of the cutting elements, which are then planes; 0 or more (parameter `Gap`). Absent: 0."),
            opt("bodies", Ty::Arr(&Ty::Arr(UINT)), "The keys (see `Piece`, `behind`) of the pieces that were given a body, also of those whose body was deleted since. Absent: none."),
        ]),
    },
    TypeDef {
        name: "SplitTool",
        doc: "A cutting element of a split beside the first one.",
        shape: Shape::Object(&[
            req("id", *UINT, "Its number in this split, greater than 0 (the first cutting element, `cutter`, is 0); it stays while others come and go."),
            req("cutter", Ty::Obj("Reference"), "The cutting element, as `cutter` of the split."),
            req("other_side", Ty::Bool, "`true`: the body of the split keeps the side its normal points away from."),
        ]),
    },
    TypeDef {
        name: "Piece",
        doc: "What the body of a piece begins with: one of the results of a feature that makes several bodies.",
        shape: Shape::Object(&[
            req("of", *UINT, "The id of the feature that made it: a split, the mould halves or a `Frame`."),
            req("behind", Ty::Arr(UINT), "Of a frame: the key of the bar or plate (see `BarFrame`). Of a split: the numbers of the cutting elements the piece lies behind (on the side their normals point away from), ascending; empty: in front of all. The core of a mould: `[0]`."),
        ]),
    },
    TypeDef {
        name: "MouldHalves",
        doc: "Mould Halves: a block around a body that is scaled for the shrinkage, parted and emptied. The cavity, which goes off along the pull, begins its body with this; the core is the `Piece` of it behind `0`.",
        shape: Shape::Object(&[
            req("body", Ty::Opt(UINT), "The id of the body to be moulded; it stays as it is. `null`: the feature fails."),
            opt("pull", Ty::Obj("Reference"), "The way the cavity goes off: a line, an edge, an axis or a plane (its normal). Absent: z."),
            opt("reversed", Ty::Bool, "The other way. Absent: `false`."),
            f("shrinkage", Ty::Arr(&Ty::Num), true, "%", "Three values: the shrinkage along x, y and z of the part, in percent (parameters `Shrinkage X`, `Shrinkage Y`, `Shrinkage Z`)."),
            opt("times", Ty::Bool, "`true`: the mould is the part times one more than the shrinkage. Absent: the part divided by one less."),
            opt("walls", Ty::Obj("MouldWalls"), "Which half makes the walls along the pull. Absent: `Core`."),
            f("height", Ty::Num, false, "mm", "With `Height`: of the parting line along the pull from the zero of the part, in the scaled part (parameter `Height`). Absent: 0."),
            opt("surface", Ty::Obj("Reference"), "A surface or plane through the whole block that parts it; it is scaled with the part. Absent: a flat face."),
            opt("round", Ty::Bool, "A round block. Absent: a box."),
            f("side", Ty::Num, true, "mm", "The block beyond the part at the sides, more than 0 (parameter `Side`)."),
            f("above", Ty::Num, true, "mm", "Likewise along the pull (parameter `Above`)."),
            f("below", Ty::Num, true, "mm", "Likewise against the pull (parameter `Below`)."),
        ]),
    },
    TypeDef {
        name: "MouldWalls",
        doc: "Which half of a mould makes the walls along the pull.",
        shape: Shape::Choice(&[
            unit("Core", "The core: the line runs along their upper end."),
            unit("Cavity", "The cavity: along their lower end."),
            unit("Height", "Both, parted at `height`."),
        ]),
    },
    TypeDef {
        name: "ThickSurface",
        doc: "Thick Surface: a surface thickened by `first` along its normal and `second` against it (swapped by `flip`), the solid added to the body. Planar faces and cylindrical faces of an extrusion only.",
        shape: Shape::Object(&[
            f("first", Ty::Num, true, "mm", "First offset, along the surface's normal (parameter `First`). Default 1."),
            f("second", Ty::Num, true, "mm", "Second offset, against the normal (parameter `Second`). Default 0."),
            opt("surface", Ty::Opt(&Ty::Obj("Reference")), "The whole surface (`Plane` of a geometry feature). `null` until one is picked."),
            req("flip", Ty::Bool, "`true`: the first offset goes against the normal."),
            opt("others", Ty::Arr(&Ty::Obj("FaceOffsets")), "Faces of the surface with offsets of their own, in the order they were picked. Default empty."),
            opt("corners", Ty::Obj("WallCorners"), "How the outer side of an edge between two faces is closed. Absent: `Open`."),
        ]),
    },
    TypeDef {
        name: "WallCorners",
        doc: "The outer corners of a thickened surface.",
        shape: Shape::Choice(&[
            unit("Open", "A notch between the slabs of the two faces."),
            unit("Mitred", "The moved faces run on until they meet; a corner sharper than 60 degrees is rounded."),
            unit("Round", "A round about the edge, as large as the thickness; mitred where two thicknesses meet."),
        ]),
    },
    TypeDef {
        name: "FaceOffsets",
        doc: "A face of a Thick Surface with offsets of its own, directed as the feature's.",
        shape: Shape::Object(&[
            req("face", Ty::Obj("FaceName"), "The face, by its name in the surface."),
            f("first", Ty::Num, true, "mm", "Its first offset (parameter `Face.<n>\\First`)."),
            f("second", Ty::Num, true, "mm", "Its second offset (parameter `Face.<n>\\Second`)."),
        ]),
    },
    TypeDef {
        name: "CloseSurface",
        doc: "Close Surface: the solid a surface bounds, added to the body. A surface whose free boundaries are planar is capped there first.",
        shape: Shape::Object(&[
            opt("surface", Ty::Opt(&Ty::Obj("Reference")), "The whole surface (`Plane` of a geometry feature). `null` until one is picked."),
        ]),
    },
    TypeDef {
        name: "SurfaceSplit",
        doc: "Split of Surface Design: `element` cut by `cutter`. A surface keeps the side the cutter's normal points to unless `other_side`; a curve cut by a plane keeps the side opposite its normal, by a surface the piece that holds its start, unless `other_side`.",
        shape: Shape::Object(&[
            opt("element", Ty::Opt(&Ty::Obj("Reference")), "The whole surface or curve cut (`Plane` of a geometry feature, or a sketch). `null` until one is picked."),
            opt("cutter", Ty::Opt(&Ty::Obj("Reference")), "The cutting element: a plane, a planar face or a whole surface; for a surface also curves on it, for a curve also curves and points. `null` until one is picked."),
            req("other_side", Ty::Bool, "`true`: keep the other side."),
            opt("more", Ty::Arr(&Ty::Obj("SplitCut")), "More cutting elements after `cutter`: what the cuts before kept is cut by each in turn, each keeping its own side. Absent: none."),
            opt("as_it_is", Ty::Bool, "The cutting surfaces cut as they are. Default `false`: one that parts nothing off is carried on past its border, tangent, until it does; a curve that ends inside the surface runs on straight over it to the border."),
            opt("pieces", Ty::Arr(&Ty::Obj("SplitPiece")), "The pieces kept, chosen one by one; the sides then have no say. A result of several pieces is sewn where they meet. Absent: none, the sides decide."),
        ]),
    },
    TypeDef {
        name: "SplitCut",
        doc: "A cutting element of a Split after the first, with its side.",
        shape: Shape::Object(&[
            req("cutter", Ty::Obj("Reference"), "A plane, a planar face, a whole surface, or (cutting a curve) a point or a curve."),
            req("other_side", Ty::Bool, "`true`: keep the other side of this cutting element."),
        ]),
    },
    TypeDef {
        name: "SplitPiece",
        doc: "A piece a Split keeps: a part of the element that hangs together over edges no cut made.",
        shape: Shape::Object(&[
            req("sides", Ty::Arr(&Ty::Bool), "For `cutter` and each of `more` whether the piece lies on its other side. For a curve cut by curves or points: `false` for the piece at its start."),
            f("at", Ty::Vec3, true, "mm", "A point of the piece: of several pieces on the same sides the nearest one is meant."),
        ]),
    },
    TypeDef {
        name: "Trim",
        doc: "Trim: `first` cut by `second` and `second` by `first`, each keeping the side the other's normal points to unless its `other_*` flag, the kept pieces joined into one surface.",
        shape: Shape::Object(&[
            opt("first", Ty::Opt(&Ty::Obj("Reference")), "The first whole surface. `null` until one is picked."),
            opt("second", Ty::Opt(&Ty::Obj("Reference")), "The second whole surface. `null` until one is picked."),
            req("other_first", Ty::Bool, "`true`: the first keeps the other side of the second."),
            req("other_second", Ty::Bool, "`true`: the second keeps the other side of the first."),
            opt("more", Ty::Arr(&Ty::Obj("TrimNext")), "The elements after the second, in order. Absent: none."),
            opt("pieces", Ty::Arr(&Ty::Obj("TrimPiece")), "Of curves: the pieces between their crossings that are kept, chosen one by one; the sides then have no say. Absent: none."),
        ]),
    },
    TypeDef {
        name: "TrimNext",
        doc: "An element after the second one of a Trim: it and what the elements before it have made are cut by each other.",
        shape: Shape::Object(&[
            req("element", Ty::Obj("Reference"), "The whole surface or curve."),
            opt("other_side", Ty::Bool, "It keeps its other side. Default false."),
            opt("other_before", Ty::Bool, "What the elements before it made keeps its other side. Default false."),
        ]),
    },
    TypeDef {
        name: "TrimPiece",
        doc: "A piece of a curve of a Trim between two crossings. Curves are numbered from 0: `first`, `second`, then `more`.",
        shape: Shape::Object(&[
            req("element", Ty::Uint, "The curve it is a piece of."),
            opt("from", Ty::Uint, "The curve that crosses at its start. Absent: it begins where its curve does."),
            opt("to", Ty::Uint, "The curve that crosses at its end. Absent: it ends where its curve does."),
            opt("nth", Ty::Uint, "Which of the pieces between the same two, from 0 along the curve. Absent: 0."),
        ]),
    },
];
