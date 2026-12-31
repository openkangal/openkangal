// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: Offset, Extrapolate and Blend, the edits of finished solids and the second
//! wireframe set; types of new features go at the end.

use super::super::{f, fields, opt, req, unit, Shape, Ty, TypeDef};
use super::MEET;

pub(super) const SURFACE_OPS: &[TypeDef] = &[
    TypeDef {
        name: "GsdOffset",
        doc: "An Offset: every face of the surface moved along its outward normal, the faces, edges and vertices kept. A constant face takes the exact offset of its surface (planes, cylinders, cones, spheres and tori stay analytic, free-form faces are fitted within a tenth of the modelling tolerance); a variable face is refitted through its points moved by a distance that runs, by inverse square distance weighting, between the constant distances of the neighbours it shares edges with, so it meets them tangent continuous. The surface must be tangent continuous across its inner edges, and two tangent faces need the same distance unless one is variable. Its faces are the input faces copied (copy 1, copy 2 for the second side of `both_sides`).",
        shape: Shape::Object(&[
            opt("mode", Ty::Obj("OffsetMode"), "Which offset. Default `Offset`."),
            req("surface", Ty::Opt(&Ty::Obj("Reference")), "The surface (`Plane` of a geometry feature whose result is a sheet) or one face of any body. `null` until one is picked."),
            f("distance", Ty::Num, true, "mm", "The distance along the surface's normal (parameter `Offset`); negative goes the other way. The distance of every face that `parts` does not list."),
            opt("reversed", Ty::Bool, "Offset to the other side of the surface. Default `false`."),
            opt("both_sides", Ty::Bool, "Both sides at once, one sheet of the two offsets (`Offset` and `Rough` modes). Default `false`."),
            opt("removed", Ty::Arr(&Ty::Obj("Reference")), "Faces of the surface left out of the offset (`Offset` mode). Default empty."),
            opt("parts", Ty::Arr(&Ty::Obj("OffsetPart")), "Faces with their own distance (`Variable` mode). Default empty."),
            f("deviation", Ty::Num, false, "mm", "How far a Rough offset may lie from the exact one (parameter `Deviation`). Default 1."),
            opt("along", Ty::Obj("OffsetLaw"), "`Variable` mode: the distance runs along a curve, over every face; `parts` has no say then. Absent: it does not."),
            opt("over", Ty::Obj("Reference"), "`Variable` mode: a Layup on this surface (`Plane` of the feature); the distance is the height of its plies, made smooth over their ends, and `distance` more; `along` and `parts` have no say then. Absent: none."),
        ]),
    },
    TypeDef {
        name: "OffsetLaw",
        doc: "Along what, and how, the distance of a Variable Offset runs: a place of the surface takes the distance at the place of the curve nearest to it.",
        shape: Shape::Object(&[
            req("along", Ty::Obj("Reference"), "The curve: a sketch, a curve or an edge."),
            opt("law", Ty::Obj("SweepLaw"), "How it runs from the offset's `distance` at the start of the curve to `end` at its end, over the length. Default `Constant`."),
            f("end", Ty::Num, false, "mm", "The distance at the end of the curve (parameter `EndOffset`). Default 0."),
            opt("by", Ty::Obj("Reference"), "A Knowledge Law giving a length, over the length of the curve: it replaces both distances. Absent: none."),
        ]),
    },
    TypeDef {
        name: "OffsetMode",
        doc: "Which offset of a `GsdOffset`.",
        shape: Shape::Choice(&[
            unit("Offset", "One distance for the whole surface, with sub-elements to remove."),
            unit("Variable", "A distance per face: constant, or running between the neighbours'."),
            unit("Rough", "Every free-form face fitted within `deviation`, the faces healed together."),
        ]),
    },
    TypeDef {
        name: "OffsetPart",
        doc: "One face of a Variable Offset.",
        shape: Shape::Object(&[
            req("face", Ty::Obj("Reference"), "A face of the offset surface."),
            opt("variable", Ty::Bool, "The distance runs between the constant distances of the neighbours; `distance` is unused. Default `false`."),
            f("distance", Ty::Num, false, "mm", "The face's constant distance. Default 0."),
        ]),
    },
    TypeDef {
        name: "GsdExtrapolate",
        doc: "An Extrapolate: a surface grown past boundary edges, or a curve past one end. From every point of a boundary edge the extension runs in the face's tangent plane out of the face, square to the edge or, towards its ends, turning to follow the boundary edges that meet it there (`normal_extremities` false); tangent continuity runs straight on, curvature continuity on the circle of the surface's normal curvature that way. A curve runs on along its tangent, or on its osculating circle. Assembled, the result holds the input faces copied (copy 1) and the extensions, `Side` 1, 2, ...",
        shape: Shape::Object(&[
            opt("boundary", Ty::Arr(&Ty::Obj("Reference")), "Free edges of the surface, or one point or vertex naming the end of the curve. Default empty."),
            req("extrapolated", Ty::Opt(&Ty::Obj("Reference")), "The surface or curve (`Plane` of a geometry feature). `null` until one is picked."),
            opt("limit", Ty::Obj("ExtrapolateLimit"), "Where it stops. Default `Length`."),
            f("length", Ty::Num, true, "mm", "The length (parameter `Length`)."),
            opt("up_to", Ty::Obj("Reference"), "The plane, planar face or surface of an `UpTo` limit."),
            opt("continuity", Ty::Obj("SurfaceContinuity"), "`Tangent` or `Curvature`. Default `Tangent`."),
            opt("bend", Ty::Obj("ExtrapolateBend"), "How it bends on with `Curvature`. Default `Even`."),
            opt("normal_extremities", Ty::Bool, "Square to the boundary at its ends too. Default `false` (Tangent)."),
            opt("assemble", Ty::Bool, "The result holds the input with the extension (Assemble result). Default `true`."),
        ]),
    },
    TypeDef {
        name: "ExtrapolateBend",
        doc: "How a curvature continuous Extrapolate bends on.",
        shape: Shape::Choice(&[
            unit("Even", "On the circle of the bend at the boundary."),
            unit("Fading", "Ever less, straight at the end of the length."),
            unit("Own", "By its own equation: a free-form one by at most 0.3 of its last span."),
        ]),
    },
    TypeDef {
        name: "ExtrapolateLimit",
        doc: "Where an Extrapolate stops.",
        shape: Shape::Choice(&[
            unit("Length", "At `length` from the boundary."),
            unit("UpTo", "At the plane of `up_to`."),
        ]),
    },
    TypeDef {
        name: "SurfaceContinuity",
        doc: "How an extension or a blend meets its surface.",
        shape: Shape::Choice(&[
            unit("Point", "Through the curve only."),
            unit("Tangent", "Tangent to the surface."),
            unit("Curvature", "Tangent, with the surface's normal curvature across the curve."),
        ]),
    },
    TypeDef {
        name: "GsdBlend",
        doc: "A Blend: the surface between two curves. Both curves run from 0 to 1, every curve of a chain over its share of the chain's length (Ratio coupling); a closed curve starts at its closing point. Across, the blend runs on the quintic Hermite curve with each end's velocity and acceleration: the chord for point continuity, `tension` times the chord length along the support square to the curve for tangent continuity, and the support's normal curvature for curvature continuity. Its faces are `Side` 1, 2, ... (one between every two corners of either curve).",
        shape: Shape::Object(&[
            req("first", Ty::Obj("BlendEnd"), "The first curve and how the blend leaves its support."),
            req("second", Ty::Obj("BlendEnd"), "The second curve."),
        ]),
    },
    TypeDef {
        name: "BlendEnd",
        doc: "One side of a Blend.",
        shape: Shape::Object(&[
            req("curve", Ty::Opt(&Ty::Obj("Reference")), "The curve: a wire result, an edge, a sketch or a sketch element. `null` until one is picked."),
            opt("support", Ty::Obj("Reference"), "The surface or face the curve lies on. Without one the side is point continuous."),
            opt("continuity", Ty::Obj("SurfaceContinuity"), "Default `Tangent`."),
            f("tension", Ty::Num, true, "", "The tangent's length as a share of the distance between the curves, more than 0 (parameters `FirstTension`, `SecondTension`); default 1."),
            opt("flip", Ty::Bool, "Leave the support away from the other curve. Default `false`."),
            opt("closing", Ty::Obj("Reference"), "The closing point of a closed curve: where the blend starts on it."),
            opt("trim", Ty::Bool, "The support loses its part on the blend's side of the curve and is joined to the blend. Default `false`."),
            opt("coupled", Ty::Arr(&Ty::Obj("Reference")), "Points of the curve, each joined across the blend to the point with the same place in the other side's list, as many there."),
            opt("tension_law", Ty::Obj("SweepLaw"), "How the tension runs along the curve, from `tension` to `tension_end`; on a closed curve there and back. Default `Constant`."),
            f("tension_end", Ty::Num, false, "", "The tension at the end of the curve (parameters `FirstEndTension`, `SecondEndTension`). Default 1."),
            opt("rate", Ty::Bool, "With `Curvature`: the rate at which the support's bend changes along its section is met too. Default `false`."),
            opt("bulge", Ty::Num, "How much longer the blend runs on along the support before it turns (parameters `FirstBulge`, `SecondBulge`), -20 to 20. Default 0: as the tension gives it."),
            opt("led", Ty::Arr(&Ty::Bool), "Two values, for the start and the end of an open curve: the blend's border goes on along the border the support has there, not square to the curve. Default both `false`."),
        ]),
    },
    TypeDef {
        name: "GsdFillet",
        doc: "A Fillet between two surfaces: the round's faces are `Fillet`, those of the trimmed surfaces copies of their own.",
        shape: Shape::Object(&[
            req("first", Ty::Obj("FilletSupport"), "The first surface."),
            req("second", Ty::Obj("FilletSupport"), "The second surface."),
            f("radius", Ty::Num, true, "mm", "The ball's radius (parameter `Radius`)."),
            opt("section", Ty::Obj("FilletSection"), "The shape of the section. Default `Circular`."),
            opt("conic", Ty::Num, "`Conic`: 0.05 (flat) to 0.95 (nearly the sharp edge). Default 0.5."),
            opt("tension", Ty::Num, "`Curvature`: 0.05 to 0.95, how long the section stays by the surfaces. Default 0.5."),
            opt("untrimmed", Ty::Bool, "The surfaces stay whole and the result is the round alone. Default `false`."),
            opt("size", Ty::Obj("RoundSize"), "What gives the size of the ball. Default `Radius`."),
            f("end_radius", Ty::Num, false, "mm", "`TwoRadii`: the radius at the other end (parameter `EndRadius`); `radius` is that at the end from which the first surface lies on the left, seen from the ball. Default 5."),
            opt("variation", Ty::Obj("Variation"), "`TwoRadii`: how the one radius goes over into the other. Default `Cubic`."),
            f("width", Ty::Num, false, "mm", "`Width`: the straight distance of the lines of contact (parameter `Width`). Default 5."),
            opt("hold", Ty::Arr(&Ty::Obj("Reference")), "`HoldCurve`: edges of one of the two faces the round reaches up to. Default: none."),
            opt("long", Ty::Bool, "The round goes on past the end of the shorter surface to that of the longer one. Default `false`: it ends with the shorter one."),
            opt("stops", Ty::Arr(&Ty::Obj("Reference")), "Up to two points or planes the round begins and ends at. Default: none."),
            opt("other_part", Ty::Bool, "With one stop the shorter part of the round stays, not the longer one. Default `false`."),
            opt("whole_first", Ty::Bool, "The first surface stays whole while the second is trimmed. Default `false`."),
            opt("whole_second", Ty::Bool, "The second surface stays whole while the first is trimmed. Default `false`."),
            opt("middle", Ty::Obj("FilletSupport"), "A third surface between the two that the round takes the place of; the size then follows from the three. Default: none."),
        ]),
    },
    TypeDef {
        name: "RoundSize",
        doc: "What gives the size of the ball of a Fillet between surfaces.",
        shape: Shape::Choice(&[
            unit("Radius", "One radius."),
            unit("TwoRadii", "A radius at each end."),
            unit("Width", "The straight distance of the lines of contact."),
            unit("HoldCurve", "The edges in `hold`."),
        ]),
    },
    TypeDef {
        name: "FilletSupport",
        doc: "A surface a Fillet between surfaces rolls on.",
        shape: Shape::Object(&[
            req("surface", Ty::Opt(&Ty::Obj("Reference")), "A face (of a surface: the whole surface is trimmed; or of a solid), or a surface of one face. `null` until one is picked."),
            opt("reversed", Ty::Bool, "The ball lies on the other side. Default `false`."),
        ]),
    },
    TypeDef {
        name: "SkinFillet",
        doc: "Edges of one surface rounded. The rounds are its `Fillet` and `FilletCorner` faces, the others copies of the surface's.",
        shape: Shape::Object(&[
            req("surface", Ty::Opt(&Ty::Obj("Reference")), "The surface as a whole. `null` until an edge is picked."),
            req("fillet", Ty::Obj("EdgeFillet"), "The edges, by name in that surface, and the options of a round."),
        ]),
    },
    TypeDef {
        name: "GsdSmooth",
        doc: "A Curve Smooth. `Corners`: near each corner and each jump of curvature a curve of degree 5 takes the place of the old one, as long as the deviation allows; the rest stays. `Even`: the whole curve becomes one cubic B-spline whose bend changes evenly, nowhere farther off than the deviation.",
        shape: Shape::Object(&[
            opt("way", Ty::Obj("SmoothWay"), "What it does. Default `Corners`."),
            req("curve", Ty::Opt(&Ty::Obj("Reference")), "The curve, one chain. `null` until one is picked."),
            f("deviation", Ty::Num, true, "mm", "How far the new curve may leave the old one (parameter `Deviation`)."),
            opt("corners_only", Ty::Bool, "`Corners`: only corners are taken out, not places where the curvature jumps. Default `false`."),
            opt("ends", Ty::Obj("SmoothEnds"), "`Even`: what the ends of an open curve keep. Default `Direction`."),
        ]),
    },
    TypeDef {
        name: "SmoothWay",
        doc: "What a Curve Smooth does.",
        shape: Shape::Choice(&[
            unit("Corners", "Takes out corners and jumps of curvature."),
            unit("Even", "Evens out the whole curve."),
            unit("One", "The run becomes one curve: the line or the circle it lies on, else one cubic B-spline with few control points. Its corners stay."),
        ]),
    },
    TypeDef {
        name: "SmoothEnds",
        doc: "What the ends of an open curve keep when it is evened out.",
        shape: Shape::Choice(&[
            unit("Point", "The point."),
            unit("Direction", "The point and the direction."),
            unit("Bend", "The point, the direction and the curvature."),
        ]),
    },
    TypeDef {
        name: "TableCurve",
        doc: "A Curve from a Table (docs/design/table-curve.md): a spline through the points of a table, a smoother one near them, or lines.",
        shape: Shape::Object(&[
            req("text", Ty::Str, "The table as it was typed, pasted or read: comma, semicolon or tab separated, or with blanks between the numbers; lines end with a line break."),
            opt("file", Ty::Str, "Where it was read from; Update reads it again. Absent: no file."),
            req("columns", Ty::Arr(&Ty::Uint), "The columns (from 1) of the three coordinates; 0: that coordinate is zero."),
            opt("unit", Ty::Obj("TableUnit"), "The unit of the numbers. Default `Millimetre`."),
            opt("skip", Ty::Uint, "Lines left out at the top. Absent: all before the first that has numbers in the chosen columns."),
            opt("way", Ty::Obj("TableWay"), "How the curve follows the points. Default `Through`."),
            f("tolerance", Ty::Num, true, "mm", "How far a point may lie off a smoothed curve (parameter `Tolerance`)."),
            opt("closed", Ty::Bool, "The curve comes back to its first point. Default `false`."),
            opt("corners", Ty::Arr(&Ty::Uint), "The points (from 1) where the curve has a corner. Default none."),
            f("corner_angle", Ty::Num, false, "rad", "A corner wherever the points turn by more (parameter `CornerAngle`). Absent: only the corners given."),
            opt("start", Ty::Obj("Reference"), "A direction the curve leaves its first point along, taken the way the points run."),
            opt("end", Ty::Obj("Reference"), "A direction the curve reaches its last point along."),
            opt("plane", Ty::Obj("Reference"), "The plane whose axes and normal the coordinates are along. Absent: the axes of the part."),
            f("at", Ty::Vec3, false, "mm", "Where the table's origin lies in those axes (parameters `X`, `Y`, `Z`). Default zero."),
            req("scale", Ty::Num, "Parameter `Scale`."),
            f("angle", Ty::Num, false, "rad", "The turn about the table's origin in the plane (parameter `Angle`). Default 0."),
            opt("mirrored", Ty::Bool, "The second coordinate counts the other way. Default `false`."),
            opt("cam", Ty::Obj("CamLift"), "The curve is the outline of a cam: its points come from this lift and not from `text`. Absent: no cam."),
            opt("sheet", Ty::Opt(&Ty::Obj("TableSheet")), "One surface over the rows of the table instead of a curve; `way`, `tolerance` and `closed` (along the rows) hold for it, corners and end directions do not."),
        ]),
    },
    TypeDef {
        name: "CamLift",
        doc: "A cam told by the lift of its follower, which stands along the second axis over the origin.",
        shape: Shape::Object(&[
            req("rows", Ty::Arr(&Ty::Arr(&Ty::Num)), "Two rows at least: an angle of the cam in radians, rising within one turn, and the lift there in mm. The end of the turn may be left out."),
            opt("between", Ty::Obj("CamBetween"), "How the lift goes from one row to the next. Default `Rest`."),
            f("base", Ty::Num, true, "mm", "The radius of the cam where the lift is 0 (parameter `BaseRadius`)."),
            f("roller", Ty::Num, false, "mm", "The radius of the roller on the cam (parameter `RollerRadius`). Absent: a flat plate."),
            f("beside", Ty::Num, false, "mm", "How far beside the axis of the cam the roller goes up and down (parameter `Beside`). Default 0."),
            opt("clockwise", Ty::Bool, "The cam turns clockwise. Default `false`."),
        ]),
    },
    TypeDef {
        name: "CamBetween",
        doc: "How the lift of a cam goes between two rows.",
        shape: Shape::Choice(&[
            unit("Rest", "It rests at every row."),
            unit("Steady", "Cubic pieces that never go beyond the rows."),
            unit("Smooth", "A cubic spline closed over the turn."),
        ]),
    },
    TypeDef {
        name: "TableSheet",
        doc: "A surface over the rows of a table.",
        shape: Shape::Object(&[
            req("per_row", Ty::Uint, "Points of a row; 0: an empty line parts two rows."),
            opt("closed", Ty::Bool, "From the last row back to the first. Default false."),
            req("degree", Ty::Arr(&Ty::Uint), "Across the rows and along them, 1 to 15 each."),
        ]),
    },
    TypeDef {
        name: "TableUnit",
        doc: "The unit of the numbers in a table of points.",
        shape: Shape::Choice(&[
            unit("Micrometre", "0.001 mm."),
            unit("Millimetre", "1 mm."),
            unit("Centimetre", "10 mm."),
            unit("Metre", "1000 mm."),
            unit("Inch", "25.4 mm."),
            unit("Foot", "304.8 mm."),
        ]),
    },
    TypeDef {
        name: "TableWay",
        doc: "How a curve follows the points of a table.",
        shape: Shape::Choice(&[
            unit("Through", "A spline through every point."),
            unit("Smoothed", "A smoother spline within the tolerance of every point."),
            unit("Lines", "Straight from point to point."),
        ]),
    },
    TypeDef {
        name: "GsdDevelop",
        doc: "A Develop: the flat side lies against the surface with the plane's origin on `point` and its first axis along `direction`; lengths and angles stay.",
        shape: Shape::Object(&[
            opt("way", Ty::Obj("DevelopWay"), "Default `Wrap`."),
            req("curve", Ty::Opt(&Ty::Obj("Reference")), "The curves. `null` until one is picked."),
            req("surface", Ty::Opt(&Ty::Obj("Reference")), "A face or a surface of one face that bends in one direction only. `null` until one is picked."),
            opt("plane", Ty::Obj("Reference"), "The flat side. Absent: the plane of the curve's sketch, else the plane it lies in; `Unroll`: the tangent plane at `point`."),
            opt("point", Ty::Obj("Reference"), "The place on the surface that stays with the plane's origin. Absent: the one nearest to that origin; `Unroll`: where the curve starts."),
            opt("direction", Ty::Obj("Reference"), "The direction that stays with the plane's first axis. Absent: that axis; `Unroll` without a plane: across the rulings."),
            opt("mirrored", Ty::Bool, "The flat side seen from its other face. Default `false`."),
            opt("stretch", Ty::Opt(&Ty::Obj("LeastStretch")), "The surface bends two ways and is laid flat with the least stretch; unrolling, `curve` may then be `null` for the outline of the surface. Absent: lengths stay, and a surface that bends two ways is refused."),
        ]),
    },
    TypeDef {
        name: "LeastStretch",
        doc: "How a surface that bends two ways is laid flat.",
        shape: Shape::Object(&[
            opt("keep", Ty::Opt(&Ty::Obj("Reference")), "A curve on the surface along which lengths stay."),
        ]),
    },
    TypeDef {
        name: "DevelopWay",
        doc: "Which way a Develop takes its curves.",
        shape: Shape::Choice(&[
            unit("Wrap", "From a plane onto the surface."),
            unit("Unroll", "From the surface into a plane."),
        ]),
    },
    TypeDef {
        name: "RemoveFace",
        doc: "Remove Face: faces of the body taken away and the gap closed by extending their neighbours, as if the boss, rib or round they made had never been modelled.",
        shape: Shape::Object(&[
            req("faces", Ty::Arr(&Ty::Obj("FaceName")), "The faces to remove, by name in the body before the feature, in selection order."),
            opt("keep", Ty::Arr(&Ty::Obj("FaceName")), "Faces that must stay: the feature fails, naming them, when healing would take one away. Default empty."),
        ]),
    },
    TypeDef {
        name: "ReplaceFace",
        doc: "Replace Face: faces of the body replaced by a surface, their neighbours extended or trimmed to meet it.",
        shape: Shape::Object(&[
            req("faces", Ty::Arr(&Ty::Obj("FaceName")), "The faces to replace, by name in the body before the feature, in selection order."),
            opt("surface", Ty::Opt(&Ty::Obj("Reference")), "The replacing surface: a plane, a face or a surface result. Default `null`: the feature fails."),
            opt("reverse", Ty::Bool, "Keep the material on the other side of the surface. Default `false`."),
        ]),
    },
    TypeDef {
        name: "MoveFace",
        doc: "Move Face: faces of the body moved, turned or given another radius, whatever made them; their neighbours are run on or cut back, and rounds beside them keep their radius.",
        shape: Shape::Object(&[
            req("faces", Ty::Arr(&Ty::Obj("FaceName")), "The faces, by name in the body before the feature, in selection order."),
            req("way", Ty::Obj("MoveWay"), "How they move."),
            opt("smooth", Ty::Bool, "Faces that run smoothly on from them move with them; `false`: such faces refuse the feature. Default `true`."),
        ]),
    },
    TypeDef {
        name: "MoveWay",
        doc: "How the faces of a Move Face move.",
        shape: Shape::Choice(&[
            fields("Shift", &[
                f("distance", Ty::Num, true, "mm", "How far, negative the other way (parameter `Distance`)."),
                opt("direction", Ty::Obj("Reference"), "A line, an edge, an axis or the normal of a plane. Absent: square to the first face, out of the material."),
            ], "By a distance along a direction."),
            fields("Turn", &[
                f("angle", Ty::Num, true, "rad", "Right-handed about the axis, below 180 degrees (parameter `Angle`)."),
                opt("axis", Ty::Obj("Reference"), "A line, an edge or an axis. Absent: the line through the middle of the first face along its longest edge."),
            ], "About an axis."),
            fields("Size", &[
                f("radius", Ty::Num, true, "mm", "The new radius of the bores, pins or rounds, greater than 0 (parameter `Radius`)."),
            ], "Another radius in the same place."),
        ]),
    },
    TypeDef {
        name: "RemoveLump",
        doc: "Remove Lump: the separate pieces of a body holding a face to remove are taken away; with faces to keep, every piece holding none of them goes too.",
        shape: Shape::Object(&[
            req("faces", Ty::Arr(&Ty::Obj("FaceName")), "Faces of the lumps to remove, by name in the body before the feature."),
            opt("keep", Ty::Arr(&Ty::Obj("FaceName")), "Faces of the lumps to keep; the other lumps are removed. Default empty."),
        ]),
    },
    TypeDef {
        name: "UnionTrim",
        doc: "Union Trim: the operated body united with the body this feature is in, without the pieces of either that stand out of the other and are to go. The operated body is shown under the feature like that of an Add.",
        shape: Shape::Object(&[
            req("body", Ty::Uint, "Id of the operated body, as in `BodyOperation`."),
            opt("remove", Ty::Arr(&Ty::Obj("FaceName")), "Faces of either body; the pieces they bound go. Default empty."),
            opt("keep", Ty::Arr(&Ty::Obj("FaceName")), "Faces of either body; of a body with one, only the pieces these faces bound stay. Default empty."),
            opt("without_middle", Ty::Bool, "The piece both bodies share goes too. Default `false`."),
        ]),
    },
    TypeDef {
        name: "SolidCombine",
        doc: "Solid Combine: the material common to the extrusions of two profiles, each along its own direction through everything, added like a Pad. Faces swept by the first profile are `Side`, by the second `OtherSide`.",
        shape: Shape::Object(&[
            opt("first", Ty::Opt(&Ty::Uint), "Id of the first profile's sketch, or of the feature that made the face or curve in `first_profile`. Default `null`: the feature fails."),
            opt("second", Ty::Opt(&Ty::Uint), "The same for the second profile; the directions of the two are not parallel. Default `null`."),
            opt("first_profile", Ty::Obj("ProfileSource"), "What of `first` is the profile, or a face or curve in its place. Absent: the whole sketch."),
            opt("second_profile", Ty::Obj("ProfileSource"), "The same for `second`."),
            opt("first_direction", Ty::Obj("Reference"), "The direction the first profile is extruded along: a line, a straight edge, a plane (its normal) or an axis, not in the plane of the profile. Absent: normal to the profile."),
            opt("second_direction", Ty::Obj("Reference"), "The same for the second profile."),
        ]),
    },
    TypeDef {
        name: "CurveOffset3D",
        doc: "A 3D Curve Offset: every point of the curve moved by `distance` along the pulling direction crossed with the curve's tangent, so it keeps its height along the direction. Lines stay lines, others are cubic B-splines through offset points; outer corners get an arc of the distance about the pulling direction, inner corners are trimmed where the offsets meet. A wire.",
        shape: Shape::Object(&[
            req("curve", Ty::Opt(&Ty::Obj("Reference")), "The curve: a wire result, an edge or a sketch, in one piece. `null` until one is picked."),
            req("direction", Ty::Opt(&Ty::Obj("Reference")), "The pulling direction: a line, an edge, a plane (its normal) or an axis. `null` until one is picked."),
            f("distance", Ty::Num, true, "mm", "The offset, more than 0 (parameter `Offset`)."),
            opt("reversed", Ty::Bool, "Offset to the other side. Default `false`."),
        ]),
    },
    TypeDef {
        name: "Combine",
        doc: "A Combine: the curve where the extrusion of `first` along its direction crosses the extrusion of `second` along its own. Without directions (Normal) each curve is extruded along the normal of its plane. A wire.",
        shape: Shape::Object(&[
            req("first", Ty::Opt(&Ty::Obj("Reference")), "The first curve. `null` until one is picked."),
            req("second", Ty::Opt(&Ty::Obj("Reference")), "The second curve. `null` until one is picked."),
            opt("first_direction", Ty::Obj("Reference"), "The first curve's direction (Along directions). Absent: Normal."),
            opt("second_direction", Ty::Obj("Reference"), "The second curve's direction."),
        ]),
    },
    TypeDef {
        name: "ReflectLine",
        doc: "A Reflect Line: the curves of the support where the angle between the direction and the surface's normal (or its tangent plane, `tangent`) is `angle`. Traced on the faces' parameters and fitted. A wire.",
        shape: Shape::Object(&[
            req("support", Ty::Opt(&Ty::Obj("Reference")), "A surface, a solid's skin or a face. `null` until one is picked."),
            req("direction", Ty::Opt(&Ty::Obj("Reference")), "A line, an edge, a plane or an axis. `null` until one is picked."),
            opt("source", Ty::Obj("Reference"), "In place of the direction: the way from each place of the surface to this point."),
            f("angle", Ty::Num, true, "rad", "From 0 to pi (parameter `Angle`); pi/2 from the normal gives the silhouette."),
            opt("tangent", Ty::Bool, "The angle is from the tangent plane. Default `false` (from the normal)."),
        ]),
    },
    TypeDef {
        name: "Spine",
        doc: "A Spine: a curve through the middle of every planar section, in order, leaving each along its plane's normal; through a plane it passes at the point nearest the previous section. A wire.",
        shape: Shape::Object(&[
            req("sections", Ty::Arr(&Ty::Obj("Reference")), "Planar curves or planes, in order; two at least."),
        ]),
    },
    TypeDef {
        name: "IsoCurve",
        doc: "An Isoparametric Curve: the curve of a face along which one surface parameter keeps its value at the point (the face's nearest point). A wire, cut to the face.",
        shape: Shape::Object(&[
            req("support", Ty::Opt(&Ty::Obj("Reference")), "The face or one-face surface. `null` until one is picked."),
            req("point", Ty::Opt(&Ty::Obj("Reference")), "The point it runs through. `null` until one is picked."),
            opt("swapped", Ty::Bool, "Along the other parameter. Default `false`."),
            opt("more", Ty::Arr(&Ty::Obj("Reference")), "Further points, a curve through each in the same wire."),
        ]),
    },
    TypeDef {
        name: "SpiralMode",
        doc: "How a Spiral's extent is given.",
        shape: Shape::Choice(&[
            unit("AngleRadius", "Revolutions and end angle, end radius."),
            unit("AnglePitch", "Revolutions and end angle, pitch."),
            unit("RadiusPitch", "End radius and pitch."),
        ]),
    },
    TypeDef {
        name: "Spiral",
        doc: "A Spiral: a planar curve about the centre whose radius changes evenly with the angle turned (Archimedean), from `start_radius` at the reference direction. A wire.",
        shape: Shape::Object(&[
            req("support", Ty::Opt(&Ty::Obj("Reference")), "The plane or planar face. `null` until one is picked."),
            req("center", Ty::Opt(&Ty::Obj("Reference")), "The centre point, projected onto the plane. `null` until one is picked."),
            opt("reference", Ty::Obj("Reference"), "Where angle 0 points. Absent: the plane's first axis."),
            opt("mode", Ty::Obj("SpiralMode"), "Default `AngleRadius`."),
            f("start_radius", Ty::Num, true, "mm", "Parameter `StartRadius`."),
            f("end_radius", Ty::Num, true, "mm", "Parameter `EndRadius` (`AngleRadius`, `RadiusPitch`)."),
            f("revolutions", Ty::Num, true, "", "Whole turns, parameter `Revolutions` (`AngleRadius`, `AnglePitch`)."),
            f("end_angle", Ty::Num, true, "rad", "Past the turns, parameter `EndAngle`."),
            f("pitch", Ty::Num, true, "mm", "Radius gained per turn, parameter `Pitch` (`AnglePitch`, `RadiusPitch`)."),
            opt("clockwise", Ty::Bool, "Turn clockwise about the plane's normal. Default `false`."),
        ]),
    },
    TypeDef {
        name: "ExtremumDirection",
        doc: "One direction of an Extremum.",
        shape: Shape::Object(&[
            req("direction", Ty::Opt(&Ty::Obj("Reference")), "A line, an edge, a plane or an axis. `null` until one is picked."),
            req("max", Ty::Bool, "Furthest along it (else least far)."),
        ]),
    },
    TypeDef {
        name: "Extremum",
        doc: "An Extremum: the point of the element furthest (or least far) along `first`; `second` and `third` choose among points extreme alike. A point.",
        shape: Shape::Object(&[
            req("element", Ty::Opt(&Ty::Obj("Reference")), "A curve, a surface, a face, a body or points. `null` until one is picked."),
            req("first", Ty::Obj("ExtremumDirection"), "The first direction."),
            opt("second", Ty::Obj("ExtremumDirection"), "The second direction. Absent: none."),
            opt("third", Ty::Obj("ExtremumDirection"), "The third direction. Absent: none."),
        ]),
    },
    TypeDef {
        name: "PolarKind",
        doc: "What an Extremum Polar looks for.",
        shape: Shape::Choice(&[
            unit("MaxRadius", "The point furthest from the origin."),
            unit("MinRadius", "The point nearest the origin."),
            unit("MaxAngle", "The point at the largest angle from the reference direction (0 to 2 pi, counter-clockwise about the support's normal)."),
            unit("MinAngle", "The point at the smallest angle."),
        ]),
    },
    TypeDef {
        name: "ExtremumPolar",
        doc: "An Extremum Polar: the point of a planar contour with the largest or smallest radius or angle about an origin in the support plane. A point.",
        shape: Shape::Object(&[
            req("kind", Ty::Obj("PolarKind"), "What it looks for."),
            req("contour", Ty::Opt(&Ty::Obj("Reference")), "A planar curve. `null` until one is picked."),
            req("support", Ty::Opt(&Ty::Obj("Reference")), "The contour's plane. `null` until one is picked."),
            opt("origin", Ty::Obj("Reference"), "The origin, projected onto the plane. Absent: the plane's origin."),
            opt("reference", Ty::Obj("Reference"), "Angle 0. Absent: the plane's first axis."),
        ]),
    },
    TypeDef {
        name: "SewSurface",
        doc: "Sew Surface: the surface becomes part of the body's boundary. When its boundary lies on the body's faces the material it closes off is added (the surface outside the body) or removed (inside it); when it cuts the body through, the side away from its normal is kept, as Split does. Faces from the surface are copied by the feature (copy 1).",
        shape: Shape::Object(&[
            req("surface", Ty::Opt(&Ty::Obj("Reference")), "The surface: a surface result, a face or a sheet. `null` until one is picked."),
            opt("other_side", Ty::Bool, "For a surface cutting through: keep the other side. Default `false`."),
        ]),
    },
    TypeDef {
        name: "TritangentFillet",
        doc: "Tritangent Fillet: the face to remove replaced by a round that touches it and the two faces to fillet; the radius follows from the faces (half the width of a rib).",
        shape: Shape::Object(&[
            req("faces", Ty::Arr(&Ty::Obj("FaceName")), "The two faces to fillet (the sides of a rib), by name in the body before the feature."),
            req("removed", Ty::Arr(&Ty::Obj("FaceName")), "The face to remove (the top of the rib): one name."),
        ]),
    },
    TypeDef {
        name: "FaceFillet",
        doc: "Face-Face Fillet: a ball rolls between two faces of the body, across steps, gaps and edges between them; the round takes the place of whatever lies between the lines it touches them along.",
        shape: Shape::Object(&[
            req("faces", Ty::Arr(&Ty::Obj("FaceName")), "The two faces, by name in the body before the feature."),
            req("radius", Ty::Num, "The ball's radius in mm (parameter `Radius`); greater than 0. With the size `TwoRadii` the one at the end from which the first face lies on the left, seen from outside; not used with `HoldCurve`."),
            opt("size", Ty::Obj("FaceFilletSize"), "What gives the size. Absent: `Radius`."),
            opt("end_radius", Ty::Num, "With `TwoRadii`, the radius in mm at the other end (parameter `EndRadius`); greater than 0. Absent: 5."),
            opt("variation", Ty::Obj("Variation"), "With `TwoRadii`, how the radius goes over from one end to the other. Absent: `Cubic`."),
            opt("hold", Ty::Arr(&MEET), "With `HoldCurve`, edges of one of the two faces that follow each other smoothly, by the faces that meet there in the body before the feature: the round touches that face along them. Absent: none."),
            opt("section", Ty::Obj("FilletSection"), "The shape of the section. Absent: `Circular`."),
            opt("conic", Ty::Num, "The conic parameter, 0.05 to 0.95 (parameter `ConicParameter`). Absent: 0.5."),
            opt("tension", Ty::Num, "The tension of a curvature continuous section, 0.05 to 0.95 (parameter `Tension`). Absent: 0.5."),
        ]),
    },
    TypeDef {
        name: "FaceFilletSize",
        doc: "What gives the size of a face-face fillet.",
        shape: Shape::Choice(&[
            unit("Radius", "One radius (`radius`)."),
            unit("TwoRadii", "A radius at each end (`radius` and `end_radius`)."),
            unit("HoldCurve", "The edges in `hold`: the ball is as large everywhere as it takes to touch their face along them."),
        ]),
    },
    TypeDef {
        name: "AxisToAxis",
        doc: "Axis To Axis: the body's solid moved by the rigid motion that takes the reference axis system onto the target one (origin onto origin, X onto X, Y onto Y). Every face keeps its topological name.",
        shape: Shape::Object(&[
            req("reference", Ty::Obj("Reference"), "The axis system the body is placed by: `Plane` with the id of an axis system feature, or a `Frame` of one (any part stands for its system); a `Frame` without `system` is the part's own axes."),
            req("target", Ty::Obj("Reference"), "The axis system the body goes to, given as `reference`."),
        ]),
    },
    TypeDef {
        name: "Affinity",
        doc: "Affinity: the body's solid stretched about an axis system by a ratio along each of its axes. It is done as a uniform scaling by the ratio two axes share, then a scaling along each axis whose ratio differs; a curved face that would leave its analytic class (a cylinder across its axis, a sphere unless all ratios are equal) fails with the face named. Every face keeps its topological name.",
        shape: Shape::Object(&[
            opt("origin", Ty::Obj("Reference"), "The origin: a point, vertex, sketch point or `Frame` origin. Absent: the part origin."),
            opt("plane", Ty::Obj("Reference"), "The XY plane: a plane, a planar face or a `Frame` plane; its normal is Z. Absent: the part's XY plane."),
            opt("axis", Ty::Obj("Reference"), "The X axis, seen in the XY plane: a line, a straight edge, an axis. Absent: the part's X axis seen in the plane (the plane's own first axis when X is normal to it)."),
            req("ratios", Ty::Arr(&Ty::Num), "The ratios along X, Y and Z, each greater than 0; 1 leaves that direction as it is."),
        ]),
    },
    // new-tool: format type
];
