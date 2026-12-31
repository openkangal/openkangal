// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: Axis systems, geometrical sets, points, lines and planes, with the scaling
//! and the user pattern (docs/design/features.md §16 and §18).

use super::super::{f, fields, opt, req, unit, Shape, Ty, TypeDef};
use super::UINT;

pub(super) const REFERENCE: &[TypeDef] = &[
    TypeDef {
        name: "AxisSystemDef",
        doc: "How an axis system is defined.",
        shape: Shape::Choice(&[fields(
            "Standard",
            &[
                opt("origin", Ty::Obj("Reference"), "The origin: a point, a vertex, a sketch point. Absent: the part origin."),
                opt("x", Ty::Obj("Reference"), "The X direction: a line, a straight edge, a sketch line, a plane or planar face (its normal), a face's axis, a `Frame` axis. Absent: completed from the others."),
                opt("y", Ty::Obj("Reference"), "The Y direction, as `x`."),
                opt("z", Ty::Obj("Reference"), "The Z direction, as `x`."),
                opt("reversed", Ty::Arr(&Ty::Bool), "Reverse of X, Y and Z: three booleans. Default all `false`. The first given axis (X, Y, Z order) is kept, the next given one (else the part axis least parallel to it) is made perpendicular to it in their common plane, the third follows right-handed; a given third axis must agree. A left-handed result is refused."),
            ],
            "An origin and up to three axis directions; without any, the part's origin and axes.",
        ), fields(
            "Euler",
            &[
                opt("origin", Ty::Obj("Reference"), "The point `at` is measured from. Absent: the part origin."),
                req("at", Ty::Arr(&Ty::Num), "The origin from that point along the part's X, Y and Z axes (mm)."),
                req("angles", Ty::Arr(&Ty::Num), "The turns of the part's axes (radians): about Z, then about the X so made, then about the Z so made."),
            ],
            "An origin and axes by numbers.",
        )]),
    },
    TypeDef {
        name: "FrameRef",
        doc: "A part of an axis system, or of the part origin.",
        shape: Shape::Object(&[
            opt("system", Ty::Uint, "Id of an `AxisSystem` feature. Absent: the part origin (its point and its X, Y, Z axes; its planes are the origin plane features)."),
            req("part", Ty::Obj("FramePart"), "Which part."),
        ]),
    },
    TypeDef {
        name: "FramePart",
        doc: "A part of an axis system.",
        shape: Shape::Choice(&[
            unit("Origin", "The origin point."),
            unit("X", "The X axis: a line through the origin along X (unbounded)."),
            unit("Y", "The Y axis."),
            unit("Z", "The Z axis."),
            unit("Xy", "The plane of X and Y: origin, `x` = X, `y` = Y (normal Z)."),
            unit("Yz", "The plane of Y and Z: `x` = Y, `y` = Z (normal X)."),
            unit("Zx", "The plane of Z and X: `x` = Z, `y` = X (normal Y)."),
        ]),
    },
    TypeDef {
        name: "Scaling",
        doc: "A scaling of the body's solid. Every face keeps its topological name.",
        shape: Shape::Object(&[
            req("reference", Ty::Obj("Reference"), "A point, vertex, sketch point or `Frame` origin (uniform scaling about it), or a plane, planar face or `Frame` plane (scaling along its normal, the plane fixed). Along a normal, a body with a cylinder or cone whose axis is not along the normal, or with a sphere or torus, fails (the result would not be an analytic surface)."),
            req("ratio", Ty::Num, "The factor, greater than 0."),
        ]),
    },
    TypeDef {
        name: "UserPattern",
        doc: "A user pattern: copy `1 + k` is the object moved from the anchor to the `k`-th point element of the positions' sketch (in element order, construction points too); no turn. A copy that lands on the original or an earlier copy is not made.",
        shape: Shape::Object(&[
            opt("positions", Ty::Opt(&Ty::Uint), "Id of the sketch of points. `null`: none yet (the pattern then fails)."),
            opt("anchor", Ty::Obj("Reference"), "The point of the object put on each position: a point, a vertex, a sketch point. Absent: the object's centre of gravity (the volume of its solid, or of the tools of the features it lists), projected onto the positions' sketch plane."),
            req("objects", Ty::Arr(UINT), "As for a rectangular pattern."),
            req("skipped", Ty::Arr(UINT), "As for a rectangular pattern (instance numbers 2 or more)."),
            opt("keep_specs", Ty::Bool, "As for a rectangular pattern. Default `false`."),
            opt("places", Ty::Obj("Places"), "A filled face or a table instead of `positions`. Absent: `positions`."),
            opt("rules", Ty::Obj("CopyRules"), "Sizes that change from copy to copy, and what a copy that misses the part does. Default: all copies equal, misses counted."),
        ]),
    },
    TypeDef {
        name: "Crown",
        doc: "The crown definition of a circular pattern: the angular instances repeated on further circles, outward along the direction from the axis to the centre of the object's box. The cell `k + c n` is angular instance `k` on circle `c` (`n` angular instances, both 0-based); the original's cell is instance 1, the others are numbered 2, 3, .. in cell order (with both rows 1: instance `1 + k + c n`).",
        shape: Shape::Object(&[
            req("circles", Ty::Uint, "The number of circles, the original's included, 1 or more (1: no crowns). At most 1000 instances in all."),
            req("mode", Ty::Obj("CrownMode"), "Which value gives the radial step."),
            f("spacing", Ty::Num, true, "mm", "Between two circles (`CircleSpacing`, `SpacingThickness`); not 0, negative goes inward."),
            f("thickness", Ty::Num, true, "mm", "From the first circle to the last (`CrownThickness`: the step is `thickness / (circles - 1)`; `SpacingThickness`: as many circles as fit, `floor(thickness / spacing) + 1`, the same sign as `spacing`)."),
            req("radial_alignment", Ty::Bool, "Each instance turns with its place; `false`: every instance keeps the original's orientation and is only moved."),
            opt("row", Ty::Uint, "Position of Object in Pattern, Row in radial direction: the circle the original lies on, 1 to `circles`; circle `c` is `c - (row - 1)` radial steps from it. Default 1; written only when not 1."),
        ]),
    },
    TypeDef {
        name: "CrownMode",
        doc: "How the crown definition gives its radial step.",
        shape: Shape::Choice(&[
            unit("CircleSpacing", "`circles` and `spacing`."),
            unit("CrownThickness", "`circles` and `thickness`."),
            unit("SpacingThickness", "`spacing` and `thickness`; `circles` is not used."),
        ]),
    },
    TypeDef {
        name: "GeometricalSet",
        doc: "A geometrical set.",
        shape: Shape::Object(&[opt("father", Ty::Uint, "Id of the geometrical set this one is nested in; shown under it in the tree, hidden with it and deleted with it. It must be a set, not this one, and the fathers must not make a loop. Absent: the set is directly under the part.")]),
    },
    TypeDef {
        name: "PointDef",
        doc: "How a reference point is defined.",
        shape: Shape::Choice(&[
            fields(
                "Coordinates",
                &[
                    f("x", Ty::Num, true, "mm", "Along the model's x axis."),
                    f("y", Ty::Num, true, "mm", "Along the model's y axis."),
                    f("z", Ty::Num, true, "mm", "Along the model's z axis."),
                    req("reference", Ty::Opt(&Ty::Obj("Reference")), "The point the coordinates start from: a reference point, a vertex or a sketch point; `null`: the origin."),
                ],
                "X, Y, Z from the origin or from a reference point.",
            ),
            fields(
                "OnCurve",
                &[
                    req("curve", Ty::Obj("Reference"), "A straight or circular edge, a reference line, or a sketch line, circle or arc."),
                    req("measure", Ty::Obj("CurveMeasure"), "Whether `distance` or `ratio` places the point."),
                    f("distance", Ty::Num, true, "mm", "Along the curve from its start (its end when `reversed`), 0 to the curve's length."),
                    req("ratio", Ty::Num, "Of the curve's length, 0 (the start) to 1 (the end)."),
                    req("reversed", Ty::Bool, "Measured from the curve's end."),
                ],
                "On a curve.",
            ),
            fields(
                "OnPlane",
                &[
                    req("plane", Ty::Obj("Reference"), "A plane feature or a planar face."),
                    f("h", Ty::Num, true, "mm", "Along the plane's x axis."),
                    f("v", Ty::Num, true, "mm", "Along the plane's y axis."),
                    req("reference", Ty::Opt(&Ty::Obj("Reference")), "The point whose projection onto the plane H and V start from; `null`: the origin's projection."),
                ],
                "On a plane.",
            ),
            fields(
                "Center",
                &[req("element", Ty::Obj("Reference"), "A circular edge, a sketch circle or arc (its centre), a cylindrical face (the origin of its frame, on the axis) or a spherical face (its centre).")],
                "The centre of a circle or a sphere.",
            ),
            fields(
                "Middle",
                &[
                    req("face", Ty::Obj("Reference"), "A face of a body."),
                    opt("whole", Ty::Bool, "The centre of mass of the body of the face, as it is at this point of the part. Default `false`: the centre of area of the face."),
                ],
                "The middle of a face or of its body.",
            ),
            fields(
                "Nearest",
                &[
                    req("first", Ty::Obj("Reference"), "The point lies on this: a face, a plane, a curve or a point."),
                    req("second", Ty::Obj("Reference"), "It is the nearest one to this."),
                ],
                "The point of one element nearest to another; two parallel lines give the middle of what they lie side by side on.",
            ),
            fields(
                "Between",
                &[
                    req("first", Ty::Obj("Reference"), "A point."),
                    req("second", Ty::Obj("Reference"), "A point."),
                    req("ratio", Ty::Num, "The point is `first + ratio (second - first)`; 0.5 is the middle."),
                    req("reversed", Ty::Bool, "The ratio is measured from `second`."),
                ],
                "Between two points.",
            ),
            fields(
                "TangentOnCurve",
                &[
                    req("curve", Ty::Obj("Reference"), "A circular edge or a sketch circle or arc."),
                    req("direction", Ty::Obj("Reference"), "A line, a straight edge, a plane (its normal) or an axis; projected onto the circle's plane, not normal to it."),
                    req("other", Ty::Bool, "The second solution: of the two points of the circle (within the arc) where the tangent is along the direction, the other one."),
                ],
                "Where the curve's tangent is parallel to a direction.",
            ),
            fields(
                "OnSurface",
                &[
                    req("surface", Ty::Obj("Reference"), "A plane, a planar face, or a cylindrical, conical, spherical or toroidal face."),
                    req("direction", Ty::Opt(&Ty::Obj("Reference")), "A line, a straight edge, a plane (its normal) or an axis, projected onto the tangent plane at the start; `null`: the x axis of the plane or of the tangent plane."),
                    f("distance", Ty::Num, true, "mm", "From the start along the direction (parameter `Length`); on a curved face the moved point is projected back onto the surface."),
                    req("reference", Ty::Opt(&Ty::Obj("Reference")), "The point whose projection onto the surface is the start; `null`: the origin's projection."),
                    f("across", Ty::Opt(&Ty::Num), false, "mm", "Walked straight over the surface: `distance` along the direction, then this square to it, to the left seen from the outward normal (parameter `Across`); absent: moved in the tangent plane and projected back."),
                ],
                "On a surface, at a distance from a point along a direction.",
            ),
            fields(
                "Explicit",
                &[
                    f("at", Ty::Vec3, true, "mm", "Where the point is, as last taken from its source."),
                    req("link", Ty::Opt(&Ty::Obj("ExternalLink")), "Where the source is; `null`: isolated (it keeps where it is)."),
                ],
                "An external reference (design in context): a vertex or the centre of a sphere of another component of a product, copied in the part's frame and kept where its source is.",
            ),
        ]),
    },
    TypeDef {
        name: "CurveMeasure",
        doc: "How a point is placed on a curve.",
        shape: Shape::Choice(&[
            unit("Distance", "`distance`."),
            unit("Ratio", "`ratio`."),
        ]),
    },
    TypeDef {
        name: "LineDef",
        doc: "How a reference line is defined. A line is finite; its two ends follow from the definition. A side may be infinite (`length`): it then reaches 100000 mm.",
        shape: Shape::Choice(&[
            fields(
                "PointPoint",
                &[
                    req("first", Ty::Obj("Reference"), "A point."),
                    req("second", Ty::Obj("Reference"), "Another point, not coincident."),
                    f("start", Ty::Num, true, "mm", "How far the line goes on before `first`."),
                    f("end", Ty::Num, true, "mm", "How far the line goes on after `second`."),
                    opt("length", Ty::Obj("LineLength"), "Which ends are limited; absent: both (`Length`)."),
                    opt("mirrored", Ty::Bool, "Limited both ways by `end`: Point-Point lines go `end` on past both points, the others from `-end` to `end`; `start` is not used. Absent: false."),
                ],
                "Through two points.",
            ),
            fields(
                "PointDirection",
                &[
                    req("point", Ty::Obj("Reference"), "A point."),
                    req("direction", Ty::Obj("Reference"), "A line, a straight edge, a sketch line, a plane or planar face (its normal) or a cylindrical face (its axis)."),
                    f("start", Ty::Num, true, "mm", "The start: `point + start d`."),
                    f("end", Ty::Num, true, "mm", "The end: `point + end d`; not equal to `start`."),
                    opt("length", Ty::Obj("LineLength"), "Which ends are limited; absent: both (`Length`)."),
                    opt("mirrored", Ty::Bool, "Limited both ways by `end`: Point-Point lines go `end` on past both points, the others from `-end` to `end`; `start` is not used. Absent: false."),
                    req("reversed", Ty::Bool, "`d` is the direction turned round."),
                ],
                "Through a point along a direction `d`.",
            ),
            fields(
                "Normal",
                &[
                    req("point", Ty::Obj("Reference"), "A point."),
                    req("surface", Ty::Obj("Reference"), "A plane feature or a planar face."),
                    f("start", Ty::Num, true, "mm", "The start along the normal from the point."),
                    f("end", Ty::Num, true, "mm", "The end along the normal; not equal to `start`."),
                    opt("length", Ty::Obj("LineLength"), "Which ends are limited; absent: both (`Length`)."),
                    opt("mirrored", Ty::Bool, "Limited both ways by `end`: Point-Point lines go `end` on past both points, the others from `-end` to `end`; `start` is not used. Absent: false."),
                    req("reversed", Ty::Bool, "Against the normal."),
                ],
                "Through a point along the normal of a plane.",
            ),
            fields(
                "AngleToCurve",
                &[
                    req("curve", Ty::Obj("Reference"), "A straight or circular edge, a reference line, or a sketch line, circle or arc."),
                    req("support", Ty::Opt(&Ty::Obj("Reference")), "A plane or planar face whose normal the angle turns about; `null`: the plane of a circle or arc (a straight curve needs one). The curve's tangent is projected onto it."),
                    req("point", Ty::Obj("Reference"), "A point; the line goes through its projection onto the curve (within it)."),
                    f("angle", Ty::Num, true, "rad", "From the curve's tangent, right-handed about the support's normal; pi/2: normal to the curve (parameter `Angle`)."),
                    f("start", Ty::Num, true, "mm", "The start along the line from the projected point."),
                    f("end", Ty::Num, true, "mm", "The end; not equal to `start`."),
                    opt("length", Ty::Obj("LineLength"), "Which ends are limited; absent: both (`Length`)."),
                    opt("mirrored", Ty::Bool, "Limited both ways by `end`: Point-Point lines go `end` on past both points, the others from `-end` to `end`; `start` is not used. Absent: false."),
                    req("reversed", Ty::Bool, "The line's direction turned round."),
                ],
                "At an angle to a curve.",
            ),
            fields(
                "TangentToCurve",
                &[
                    req("curve", Ty::Obj("Reference"), "A straight or circular edge, a reference line, or a sketch line, circle or arc."),
                    req("point", Ty::Obj("Reference"), "A point; the line touches the curve at its projection onto it (within it)."),
                    f("start", Ty::Num, true, "mm", "The start along the tangent."),
                    f("end", Ty::Num, true, "mm", "The end; not equal to `start`."),
                    opt("length", Ty::Obj("LineLength"), "Which ends are limited; absent: both (`Length`)."),
                    opt("mirrored", Ty::Bool, "Limited both ways by `end`: Point-Point lines go `end` on past both points, the others from `-end` to `end`; `start` is not used. Absent: false."),
                    req("reversed", Ty::Bool, "Against the curve's direction."),
                ],
                "Tangent to a curve at a point.",
            ),
            fields(
                "Bitangent",
                &[
                    req("first", Ty::Obj("Reference"), "A circular edge, a sketch circle or arc, or a point."),
                    req("second", Ty::Obj("Reference"), "Another one in the same plane; at most one of the two is a point."),
                    req("solution", Ty::Uint, "Which of the up to four lines, from 1: with both circles on one side of the line first, then those between them."),
                    f("start", Ty::Num, true, "mm", "How far the line goes on before its place on the first."),
                    f("end", Ty::Num, true, "mm", "How far it goes on after its place on the second."),
                    opt("length", Ty::Obj("LineLength"), "Which ends are limited; absent: both (`Length`)."),
                    opt("mirrored", Ty::Bool, "It goes `end` on past both places; `start` is not used. Absent: false."),
                ],
                "Tangent to two circles, or to a circle through a point.",
            ),
            fields(
                "Bisecting",
                &[
                    req("first", Ty::Obj("Reference"), "A line."),
                    req("second", Ty::Obj("Reference"), "Another line, not the same."),
                    req("point", Ty::Opt(&Ty::Obj("Reference")), "The point the line goes through; `null`: where the lines meet (they must), or midway between parallel lines."),
                    req("other", Ty::Bool, "Solution 2: along the difference of the two unit directions instead of their sum."),
                    f("start", Ty::Num, true, "mm", "The start along the bisector."),
                    f("end", Ty::Num, true, "mm", "The end; not equal to `start`."),
                    opt("length", Ty::Obj("LineLength"), "Which ends are limited; absent: both (`Length`)."),
                    opt("mirrored", Ty::Bool, "Limited both ways by `end`: Point-Point lines go `end` on past both points, the others from `-end` to `end`; `start` is not used. Absent: false."),
                    req("reversed", Ty::Bool, "The bisector turned round."),
                ],
                "Along the bisector of two lines.",
            ),
            fields(
                "Explicit",
                &[
                    f("start", Ty::Vec3, true, "mm", "The line's start, as last taken from its source."),
                    f("end", Ty::Vec3, true, "mm", "Its end."),
                    req("link", Ty::Opt(&Ty::Obj("ExternalLink")), "Where the source is; `null`: isolated (it keeps where it is)."),
                ],
                "An external reference (design in context): a straight edge, or the axis of a cylindrical or conical face (one unit long), of another component of a product, copied in the part's frame and kept where its source is.",
            ),
        ]),
    },
    TypeDef {
        name: "LineLength",
        doc: "Which ends of a reference line are limited. An infinite side reaches 100000 mm from the line's base point.",
        shape: Shape::Choice(&[
            unit("Length", "Both ends limited by `start` and `end`."),
            unit("Infinite", "Infinite both ways; `start` and `end` are not used."),
            unit("InfiniteStart", "Infinite before the start; `end` limits the other side."),
            unit("InfiniteEnd", "Infinite past the end; `start` limits the other side."),
        ]),
    },
    TypeDef {
        name: "PlaneDef",
        doc: "How a reference plane is defined. The plane's frame follows from the definition, so a sketch on it has a stable frame.",
        shape: Shape::Choice(&[
            fields(
                "Offset",
                &[
                    req("plane", Ty::Obj("Reference"), "A plane feature or a planar face; the new plane keeps its axes."),
                    f("offset", Ty::Num, true, "mm", "Along the plane's normal."),
                    req("reversed", Ty::Bool, "Against the normal."),
                ],
                "Offset from a plane.",
            ),
            fields(
                "ParallelThroughPoint",
                &[
                    req("plane", Ty::Obj("Reference"), "A plane feature or a planar face; the new plane keeps its axes."),
                    req("point", Ty::Obj("Reference"), "The point it goes through."),
                ],
                "Parallel to a plane through a point.",
            ),
            fields(
                "Angle",
                &[
                    req("axis", Ty::Obj("Reference"), "The rotation axis: a line, a straight edge, a sketch line or a cylindrical face's axis; not normal to `plane`. The new plane's origin is its start and its x axis its direction (projected onto `plane`)."),
                    req("plane", Ty::Obj("Reference"), "The reference plane."),
                    f("angle", Ty::Num, true, "rad", "From the reference plane, right-handed about the axis; 0: parallel to it."),
                ],
                "Through an axis at an angle to a plane.",
            ),
            fields(
                "ThreePoints",
                &[
                    req("first", Ty::Obj("Reference"), "The origin."),
                    req("second", Ty::Obj("Reference"), "The x axis points to it."),
                    req("third", Ty::Obj("Reference"), "On the side of positive y; the three points do not lie on one line."),
                ],
                "Through three points.",
            ),
            fields(
                "TwoLines",
                &[
                    req("first", Ty::Obj("Reference"), "A line; its start is the origin, its direction the x axis."),
                    req("second", Ty::Obj("Reference"), "Another line; the plane is parallel to it (through it when the lines are coplanar)."),
                ],
                "Through a line, parallel to another.",
            ),
            fields(
                "PointLine",
                &[
                    req("point", Ty::Obj("Reference"), "A point not on the line."),
                    req("line", Ty::Obj("Reference"), "A line; its start is the origin, its direction the x axis."),
                ],
                "Through a point and a line.",
            ),
            fields(
                "Tangent",
                &[
                    req("surface", Ty::Obj("Reference"), "A face of a solid (planar, cylindrical, conical, spherical or toroidal), a plane feature or a planar face."),
                    req("point", Ty::Obj("Reference"), "A point; its projection onto the surface is the plane's origin. Not on the surface's axis or centre, nor projecting onto a cone's apex."),
                ],
                "Tangent to a surface at the point's projection onto it: the normal points out of the material; the x axis follows the surface's axis (cylinder, cone, torus), else the world z, y or x axis, the first not normal to the plane. On a plane: that plane through the projected point.",
            ),
            fields(
                "NormalToCurve",
                &[
                    req("curve", Ty::Obj("Reference"), "A straight or circular edge, a reference line, or a sketch line, circle or arc."),
                    req("point", Ty::Opt(&Ty::Obj("Reference")), "A point; its projection onto the curve (within it) is the plane's origin. `null`: the curve's middle."),
                ],
                "Normal to a curve: the normal is the curve's tangent at the origin; the x axis is the world z, y or x axis, the first not along the normal, made normal to it.",
            ),
            fields(
                "Equation",
                &[
                    req("a", Ty::Num, "A of `a x + b y + c z = d` (parameter `A`); `a`, `b`, `c` are not all 0."),
                    req("b", Ty::Num, "B (parameter `B`)."),
                    req("c", Ty::Num, "C (parameter `C`)."),
                    f("d", Ty::Num, true, "mm", "D (parameter `D`)."),
                    req("point", Ty::Opt(&Ty::Obj("Reference")), "The point whose projection is the plane's origin; `null`: the model origin."),
                ],
                "The plane `a x + b y + c z = d`; the normal is `(a, b, c)` made unit; the x axis as for `NormalToCurve`.",
            ),
            fields(
                "ThroughCurve",
                &[req("curve", Ty::Obj("Reference"), "A planar curve: a sketch (whole), a circle or arc, or an edge or chain of edges that lie in one plane and are not straight.")],
                "The plane of a planar curve. A circle's plane has its origin at the centre.",
            ),
            fields(
                "Between",
                &[
                    req("first", Ty::Obj("Reference"), "The first plane (a plane or a planar face)."),
                    req("second", Ty::Obj("Reference"), "The second plane."),
                    req("ratio", Ty::Num, "Where the plane lies: 0 the first plane, 1 the second (parameter `Ratio`)."),
                ],
                "The plane between two planes. Parallel planes give the plane parallel to the first at `ratio` of the distance, with the first plane's axes; planes at an angle give the plane through their common line at `ratio` of the angle between them (the normals turned to agree first: the smaller angle), its x axis along the line. The origin is the point of the plane nearest the first plane's origin.",
            ),
            fields(
                "MeanThroughPoints",
                &[req("points", Ty::Arr(&Ty::Obj("Reference")), "Three or more points, not all on one line.")],
                "The least-squares plane through the points: its origin is their centroid, its normal the direction of least spread, turned to follow the points' order round the centroid (right-handed); the x axis points to the first point not on the normal.",
            ),
            fields(
                "Explicit",
                &[
                    f("origin", Ty::Vec3, true, "mm", "The plane's origin, as last taken from its source."),
                    req("x", Ty::Vec3, "Unit vector, the plane's x direction."),
                    req("y", Ty::Vec3, "Unit vector, the plane's y direction; the normal is `x` cross `y`."),
                    req("link", Ty::Opt(&Ty::Obj("ExternalLink")), "Where the source is; `null`: isolated (it keeps where it is)."),
                ],
                "An external reference (design in context): a planar face of another component of a product, copied in the part's frame (its normal out of the source's material) and kept where its source is.",
            ),
        ]),
    },
    TypeDef {
        name: "Plane",
        doc: "A plane in space: an origin and two orthonormal directions. The normal is `x` cross `y`.",
        shape: Shape::Object(&[
            f("origin", Ty::Vec3, true, "mm", "A point of the plane, the origin of sketch coordinates on it."),
            req("x", Ty::Vec3, "Unit vector, the sketch's x direction."),
            req("y", Ty::Vec3, "Unit vector, the sketch's y direction, perpendicular to `x`."),
        ]),
    },
];
