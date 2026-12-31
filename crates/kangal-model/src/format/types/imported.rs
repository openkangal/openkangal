// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: Stored solids and meshes (docs/design/import.md).

use super::super::{f, fields, opt, req, unit, value, Shape, Ty, TypeDef};
use super::UINT;

pub(super) const IMPORTED: &[TypeDef] = &[
    TypeDef {
        name: "DatumSolid",
        doc: "An imported dead solid: a B-rep that is not parametric, added to the body as a tool. Its faces are `Imported` (element: 1 + the face's index in `solid`).",
        shape: Shape::Object(&[
            opt("source", Ty::Str, "The name of the file it came from (no folders). Absent when unknown."),
            req("solid", Ty::Obj("StoredSolid"), "The solid."),
            opt("link", Ty::Obj("ResultLink"), "Paste Special As Result With Link: the body of another part whose result this solid is; while both documents are open the solid follows it. Absent: no link (an import, As Result, or an isolated copy)."),
        ]),
    },
    TypeDef {
        name: "DatumShape",
        doc: "An imported surface, curves or points, not parametric, in a geometrical set. Its faces (of curves the edges, of points the vertices) are `Imported` (element: 1 + the index in `shape`).",
        shape: Shape::Object(&[
            opt("source", Ty::Str, "The name of the file it came from (no folders). Absent when unknown."),
            req("shape", Ty::Obj("StoredSolid"), "The shape, with no `lumps`: faces in `shells` are a surface, whose edges at its border are used once; edges without faces are curves; vertices alone are points."),
            opt("link", Ty::Obj("ExternalLink"), "The edge or face of another component it is a copy of (design in context); it follows its source. Absent: an import, or an isolated copy."),
        ]),
    },
    TypeDef {
        name: "ResultLink",
        doc: "Where a linked result (Paste Special As Result With Link) comes from: a body of another part document.",
        shape: Shape::Object(&[
            req("document", Ty::Str, "The permanent id of the source part document."),
            req("feature", Ty::Uint, "The source body."),
        ]),
    },
    TypeDef {
        name: "StoredSolid",
        doc: "A B-rep solid as the kernel holds it: vertices, edges on curves, faces on surfaces bounded by loops of co-edges, shells and lumps. Every edge is used twice, in opposite senses; the material is on the left of each co-edge seen from outside; a periodic face that wraps has a seam edge. Lengths in mm. A reader checks it when it builds the solid and refuses a damaged one (`err_datum_solid_invalid`).",
        shape: Shape::Object(&[
            req("vertices", Ty::Arr(&Ty::Vec3), "The vertices (mm)."),
            req("edges", Ty::Arr(&Ty::Obj("StoredEdge")), "The edges."),
            req("faces", Ty::Arr(&Ty::Obj("StoredFace")), "The faces."),
            req("shells", Ty::Arr(&Ty::Arr(UINT)), "Each shell: the indices of its faces."),
            req("lumps", Ty::Arr(&Ty::Arr(UINT)), "Each lump: the indices of its shells, the outer shell first, then its voids."),
        ]),
    },
    TypeDef {
        name: "StoredEdge",
        doc: "An edge of a stored solid.",
        shape: Shape::Object(&[
            req("curve", Ty::Obj("StoredCurve"), "The curve it lies on."),
            req("range", Ty::Vec2, "`[t0, t1]`: the parameters of its start and end on the curve (a line's parameter is the distance from its origin in mm; a circle's and an ellipse's the angle in radians from `x`)."),
            req("vertices", Ty::Arr(UINT), "`[start, end]`: vertex indices."),
            opt("seam", Ty::Bool, "`true`: the seam of a periodic face (used twice by that face). Default `false`."),
            opt("gap", Ty::Num, "How far the edge may lie off its faces and its vertices (mm), where the file it came from has them apart. Default 0: they meet within the modelling tolerance."),
        ]),
    },
    TypeDef {
        name: "StoredCurve",
        doc: "The curve of a stored edge.",
        shape: Shape::Choice(&[
            fields(
                "Line",
                &[
                    req("origin", Ty::Vec3, "A point of the line (mm)."),
                    req("dir", Ty::Vec3, "Unit direction."),
                ],
                "A straight line through `origin`.",
            ),
            fields(
                "Circle",
                &[
                    req("center", Ty::Vec3, "The centre (mm)."),
                    req("x", Ty::Vec3, "Unit vector to the point of angle 0."),
                    req("y", Ty::Vec3, "Unit vector to the point of angle pi/2; the axis is `x` cross `y`."),
                    f("radius", Ty::Num, true, "mm", "The radius."),
                ],
                "A circle.",
            ),
            fields(
                "Ellipse",
                &[
                    req("center", Ty::Vec3, "The centre (mm)."),
                    req("x", Ty::Vec3, "Unit vector along the major axis."),
                    req("y", Ty::Vec3, "Unit vector along the minor axis."),
                    f("a", Ty::Num, true, "mm", "The semi-axis along `x`."),
                    f("b", Ty::Num, true, "mm", "The semi-axis along `y`."),
                ],
                "An ellipse.",
            ),
            fields(
                "Bspline",
                &[
                    req("degree", Ty::Uint, "The degree, 1 or more."),
                    req("knots", Ty::Arr(&Ty::Num), "The knot vector, non-decreasing, `points` + `degree` + 1 values. Clamped: the end knots `degree` + 1 times; periodic: the period's pattern repeated."),
                    req("points", Ty::Arr(&Ty::Vec3), "The control points (mm). Periodic: the last `degree` repeat the first `degree`."),
                    opt("weights", Ty::Arr(&Ty::Num), "One positive weight per control point: a rational curve. Absent: all 1."),
                    opt("periodic", Ty::Bool, "`true`: the curve is closed and smooth through its seam, in the full periodic form. Default `false` (clamped)."),
                ],
                "A (rational) B-spline curve.",
            ),
        ]),
    },
    TypeDef {
        name: "StoredFace",
        doc: "A face of a stored solid.",
        shape: Shape::Object(&[
            req("surface", Ty::Obj("StoredSurface"), "The surface it lies on."),
            opt("reversed", Ty::Bool, "`true`: the outward normal is opposite the surface's normal. Default `false`."),
            req("loops", Ty::Arr(&Ty::Arr(&Ty::Arr(&Ty::Any))), "Its boundary loops, the outer first; each loop is a list of co-edges `[edge, reversed]` (an edge index and `true` when the loop runs the edge from end to start)."),
        ]),
    },
    TypeDef {
        name: "StoredSurface",
        doc: "The surface of a stored face. The normal of a cylinder, cone, sphere or torus points away from its axis or centre.",
        shape: Shape::Choice(&[
            value("Plane", Ty::Obj("Plane"), "A plane; its normal is `x` cross `y`."),
            fields(
                "Cylinder",
                &[
                    req("frame", Ty::Obj("Frame"), "The axis is the frame's z through its origin."),
                    f("radius", Ty::Num, true, "mm", "The radius."),
                ],
                "A cylinder.",
            ),
            fields(
                "Cone",
                &[
                    req("frame", Ty::Obj("Frame"), "The axis is the frame's z through its origin."),
                    f("radius", Ty::Num, true, "mm", "The radius in the plane of the origin."),
                    f("half_angle", Ty::Num, true, "rad", "The angle between the axis and the cone's lines; the radius grows along +z."),
                ],
                "A cone.",
            ),
            fields(
                "Sphere",
                &[
                    req("frame", Ty::Obj("Frame"), "The centre is the frame's origin."),
                    f("radius", Ty::Num, true, "mm", "The radius."),
                ],
                "A sphere.",
            ),
            fields(
                "Torus",
                &[
                    req("frame", Ty::Obj("Frame"), "The axis is the frame's z through its origin."),
                    f("major", Ty::Num, true, "mm", "The distance from the axis to the centre of the tube."),
                    f("minor", Ty::Num, true, "mm", "The radius of the tube."),
                ],
                "A torus.",
            ),
            fields(
                "Bspline",
                &[
                    req("degree", Ty::Arr(&Ty::Uint), "`[u, v]`: the degree in each direction."),
                    req("knots", Ty::Arr(&Ty::Arr(&Ty::Num)), "`[u, v]`: the knot vector of each direction, as for a curve."),
                    req("count", Ty::Arr(&Ty::Uint), "`[n_u, n_v]`: the number of control points along u and along v."),
                    req("points", Ty::Arr(&Ty::Vec3), "The `n_u` x `n_v` control points row by row: point `i * n_v + j` is the i-th along u, the j-th along v (mm)."),
                    opt("weights", Ty::Arr(&Ty::Num), "One positive weight per control point, in the order of `points`: a rational surface. Absent: all 1."),
                    opt("periodic", Ty::Arr(&Ty::Bool), "`[u, v]`: which directions are periodic (closed with a smooth seam, full periodic form). Default `[false, false]`."),
                ],
                "A (rational) tensor-product B-spline surface; its normal is `S_u` cross `S_v`.",
            ),
        ]),
    },
    TypeDef {
        name: "Frame",
        doc: "A right-handed orthonormal frame: an origin and three unit axes, `z` = `x` cross `y`.",
        shape: Shape::Object(&[
            f("origin", Ty::Vec3, true, "mm", "The origin."),
            req("x", Ty::Vec3, "Unit x axis."),
            req("y", Ty::Vec3, "Unit y axis."),
            req("z", Ty::Vec3, "Unit z axis, `x` cross `y`."),
        ]),
    },
    TypeDef {
        name: "MeshBody",
        doc: "An imported triangle mesh: shown, picked as a whole, measured (volume and centre of gravity only when it is closed), part of a clash and of an export.",
        shape: Shape::Object(&[
            opt("unit", Ty::Obj("LengthUnit"), "The unit of the stored coordinates. Default `\"mm\"`."),
            opt("source", Ty::Str, "The name of the file it came from (no folders). Absent when unknown."),
            req("mesh", Ty::Obj("MeshData"), "The triangles."),
        ]),
    },
    TypeDef {
        name: "LengthUnit",
        doc: "The unit an imported mesh's numbers are in.",
        shape: Shape::Choice(&[
            unit("mm", "Millimetre."),
            unit("cm", "Centimetre (10 mm)."),
            unit("m", "Metre (1000 mm)."),
            unit("inch", "Inch (25.4 mm)."),
        ]),
    },
    TypeDef {
        name: "MeshData",
        doc: "Triangles over shared vertices, counter-clockwise seen from outside.",
        shape: Shape::Object(&[
            req("vertices", Ty::Arr(&Ty::Vec3), "The vertices, in the mesh's unit."),
            req("triangles", Ty::Arr(&Ty::Arr(UINT)), "Each triangle: three vertex indices."),
        ]),
    },
];
