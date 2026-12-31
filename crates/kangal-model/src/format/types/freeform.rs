// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: Freeform (docs/design/freeform-core.md).

use super::super::{f, opt, req, unit, Shape, Ty, TypeDef};
use super::UINT;

pub(super) const FREEFORM: &[TypeDef] = &[
    TypeDef {
        name: "Rebuild",
        doc: "Rebuild (docs/design/freeform-core.md): its element refit as a B-spline of `count` control points and `degree` per direction. The result is a curve (one edge) or a surface (one face, `Side.1`); the reached deviation is computed on update, not stored. A trimmed face is refit whole.",
        shape: Shape::Object(&[
            opt("element", Ty::Obj("Reference"), "The curve, surface or face: a geometry feature with one edge or one face, or a face. Absent: the feature fails (the dialog waits)."),
            req("count", Ty::Arr(UINT), "`[u, v]`: control points per direction, each at least its degree + 1; a curve uses `u` (parameters `Count\\U`, `Count\\V`)."),
            req("degree", Ty::Arr(UINT), "`[u, v]`: the degree per direction, 1 to 15; a curve uses `u` (parameters `Degree\\U`, `Degree\\V`)."),
            opt("pins", Ty::Arr(&Ty::Obj("FfPin")), "`[start, end]`: what a curve's ends keep. Default `[\"Position\", \"Position\"]`."),
            opt("pin_boundary", Ty::Bool, "A surface's boundary curves are fitted first and kept. Default `true`."),
            f("within", Ty::Num, false, "mm", "The control points grow from `count` until the result lies within this distance of the element, at most 60 per direction; parameter `Deviation`. Absent: `count` as given."),
            opt("used_part", Ty::Bool, "A trimmed face is refit inside its outline only, which needs four corners; an untrimmed one is taken whole as ever. Default `false`: its whole surface."),
        ]),
    },
    TypeDef {
        name: "FfPin",
        doc: "What a rebuilt curve's end keeps of the input's.",
        shape: Shape::Choice(&[
            unit("Free", "Nothing."),
            unit("Position", "Its point."),
            unit("Tangent", "Its point and tangent."),
            unit("Curvature", "Its point, tangent and curvature."),
        ]),
    },
    TypeDef {
        name: "ControlPoints",
        doc: "Control Points: its element with control point edits applied in list order, on every update. When the element's control net is no longer `net`, the edits are not applied: the result is the element as it is, with a warning (stale). The result is a curve or a one-face surface (`Side.1`).",
        shape: Shape::Object(&[
            opt("element", Ty::Obj("Reference"), "The curve or untrimmed surface. Absent: the feature fails (the dialog waits)."),
            opt("net", Ty::Arr(UINT), "`[n, m]`: the element's control point counts the edits were made on (`m` = 1 for a curve). Default `[0, 0]`."),
            opt("edits", Ty::Arr(&Ty::Obj("CpEdit")), "The edits, in order. Written only when not empty (parameters `Edit.<n>\\Distance`, `Edit.<n>\\X`, ..., `Edit.<n>\\Radius`, n from 1)."),
            opt("symmetry", Ty::Obj("Reference"), "A plane or planar face every edit is mirrored in; the net must be symmetric about it. Absent: none."),
            opt("half", Ty::Obj("CpHalf"), "The net is one half of a shape alike on both sides of a plane: after the edits its border nearest the plane is laid onto it. Absent: no."),
            opt("stages", Ty::Arr(&Ty::Obj("CpStage")), "Edits made before on coarser nets, in order, each with what made the next net; `net` and `edits` belong to the last net. Default empty."),
        ]),
    },
    TypeDef {
        name: "CpStage",
        doc: "Edits on one net and what makes the next net of it, which has the same shape.",
        shape: Shape::Object(&[
            req("net", Ty::Arr(&Ty::Uint), "`[n, m]`: the counts the edits were made on."),
            opt("edits", Ty::Arr(&Ty::Obj("CpEdit")), "The edits, in order. Default empty."),
            opt("raise", Ty::Arr(&Ty::Uint), "`[u, v]`: how much the degree is raised, before the rows are put in. Default `[0, 0]`."),
            opt("knots", Ty::Arr(&Ty::Arr(&Ty::Num)), "`[u, v]`: new knots as shares of the direction, between 0 and 1; each puts in a row of points. Default none."),
        ]),
    },
    TypeDef {
        name: "CpEdit",
        doc: "One control point edit: a point moved, its neighbours nearer than `radius` moved by the law.",
        shape: Shape::Object(&[
            req("index", Ty::Arr(UINT), "`[i, j]`: the point, from 0 (`j` = 0 on a curve)."),
            opt("mode", Ty::Obj("CpMode"), "How the move is read. Default `\"Normal\"`."),
            opt("law", Ty::Obj("CpLaw"), "How the move falls off over the reach. Default `\"Constant\"`."),
            opt("radius", Ty::Uint, "The reach in points (index distance `d`, the larger of the two directions): a point with `0 < d < radius` moves by the law at `d / radius`, the ring at the reach and beyond stay; 0 and 1 move the point alone. Default 0."),
            opt("distance", Ty::Num, "`Normal` mode: mm along each point's normal. Default 0."),
            opt("vector", Ty::Vec3, "`Plane` mode: the move in mm in model axes; `MeshLines`: along the u mesh line, the v mesh line and the normal. Default `[0, 0, 0]`."),
            opt("also", Ty::Arr(&Ty::Obj("CpBox")), "More picked points: all move in full; a point the law reaches from several goes by the largest share. Written only when not empty."),
            opt("apart", Ty::Bool, "The two directions fade out each by its own law and the shares are multiplied. Default `false`: one law of the larger of the two index distances."),
            opt("across", Ty::Obj("CpReach"), "With `apart`: the reach in the second direction. Absent: as in the first."),
            opt("held", Ty::Arr(&Ty::Uint), "`[u0, u1, v0, v1]`: rows that stay as they are, from the first and the last row of the first direction and then of the second (1 a border's place, 2 its tangent plane too, 3 its bend). Default `[0, 0, 0, 0]`."),
            f("angle", Ty::Num, false, "rad", "`Turn` mode. Default 0."),
            opt("about", Ty::Obj("CpAxis"), "`Turn` mode: the axis through the middle of the picked points. Default `\"Normal\"`."),
            opt("factors", Ty::Vec3, "`Scale` mode: along the model axes. Default `[1, 1, 1]`."),
            opt("rounds", Ty::Uint, "`Smooth` mode: how often. Default 10."),
        ]),
    },
    TypeDef {
        name: "CpMode",
        doc: "How a control point move is read.",
        shape: Shape::Choice(&[
            unit("Normal", "Along the surface normal at each point's Greville parameter (a curve: its principal normal)."),
            unit("Plane", "By `vector` in model axes (the compass plane)."),
            unit("MeshLines", "Along the control net's own lines and the normal."),
            unit("StraightU", "The row of points `(*, j)` laid square onto the line between its ends; `radius` counts rows, `distance` and `vector` are not read."),
            unit("StraightV", "The same for the points `(i, *)`."),
            unit("Turn", "Turned by `angle` about `about`."),
            unit("Scale", "Drawn apart or together from the middle of the picked points by `factors`."),
            unit("Flatten", "Laid along its normal onto the mean plane of the picked points (at least three, not on one line)."),
            unit("Smooth", "The picked points smoothed `rounds` times by two half steps, 0.6307 and -0.6732, the neighbours weighed by one over their distance; `radius` is not read."),
            unit("Between", "The box round the picked points laid as the patch between the rows around it; it must lie inside the net. `radius` is not read."),
        ]),
    },
    TypeDef {
        name: "CpLaw",
        doc: "How a control point move falls off with s = index distance / radius; every law is 0 at s >= 1.",
        shape: Shape::Choice(&[
            unit("Constant", "1."),
            unit("Linear", "1 - s."),
            unit("Concave", "(1 - s)^2."),
            unit("Convex", "1 - s^2."),
            unit("Bell", "(1 + cos(pi s)) / 2."),
        ]),
    },
    TypeDef {
        name: "CpAxis",
        doc: "The axis points are turned about.",
        shape: Shape::Choice(&[
            unit("Normal", "The normal at the middle of the picked points."),
            unit("X", "The x axis of the model."),
            unit("Y", "The y axis."),
            unit("Z", "The z axis."),
        ]),
    },
    TypeDef {
        name: "CpBox",
        doc: "A box of control points; one point, a row or a column are boxes too.",
        shape: Shape::Object(&[
            req("from", Ty::Arr(&Ty::Uint), "`[i, j]`, the corner with the smaller numbers."),
            req("to", Ty::Arr(&Ty::Uint), "`[i, j]`, the other corner, in the box too."),
        ]),
    },
    TypeDef {
        name: "CpReach",
        doc: "The reach of an edit in the second direction.",
        shape: Shape::Object(&[
            opt("radius", Ty::Uint, "In points, as `radius` of the edit (parameter `Edit.<n>\\RadiusV`). Default 0."),
            opt("law", Ty::Obj("CpLaw"), "Default `\"Constant\"`."),
        ]),
    },
    TypeDef {
        name: "CpHalf",
        doc: "What a half ends on.",
        shape: Shape::Object(&[
            req("plane", Ty::Obj("Reference"), "A plane or planar face."),
            opt("smooth", Ty::Bool, "The row beside the border is laid square over it, so that the half and its image meet without a kink. Default `false`."),
        ]),
    },
    TypeDef {
        name: "MatchCurve",
        doc: "Match Curve: `curve` with its `end` changed to meet `target` at the target's end nearer it. The result is a curve; the reached continuity is computed on update.",
        shape: Shape::Object(&[
            opt("curve", Ty::Obj("Reference"), "The curve that changes. Absent: the feature fails."),
            opt("end", Ty::Obj("FfEnd"), "Which end moves. Default `\"End\"`."),
            opt("target", Ty::Obj("Reference"), "The curve met. Absent: the feature fails."),
            opt("order", Ty::Obj("FfOrder"), "The continuity made. Default `\"G2\"`."),
            opt("keep_other", Ty::Bool, "The other end keeps its point, tangent and curvature. Default `true`."),
            opt("at", Ty::Obj("Reference"), "A point: the target is met at its place nearest it instead of at an end."),
            opt("other_way", Ty::Bool, "With `at`: run on the other way along the target. Default `false`: the way the curve runs already."),
        ]),
    },
    TypeDef {
        name: "FfEnd",
        doc: "An end of a curve.",
        shape: Shape::Choice(&[
            unit("Start", "Its start."),
            unit("End", "Its end."),
        ]),
    },
    TypeDef {
        name: "FfOrder",
        doc: "A continuity order.",
        shape: Shape::Choice(&[
            unit("G0", "Point."),
            unit("G1", "Tangent."),
            unit("G2", "Curvature."),
            unit("G3", "The rate at which the curvature changes."),
        ]),
    },
    TypeDef {
        name: "MatchSurface",
        doc: "Match Surface: the surface `edge` bounds, changed so that boundary meets `target`. `edge` is a whole iso boundary of an untrimmed face, or a whole side of the outline of a trimmed face with four corners (its used part is refit first); `target` an iso boundary of a face's surface, whole or a part of it (a face trimmed elsewhere: the edge's own stretch is met), any other edge of a face, or a face (met where the boundary falls on it). Further sides, orders per side, a depth, a tension and such edges are solved for all sides together, up to `G2`. The result is a one-face surface (`Side.1`); the measured continuity is computed on update.",
        shape: Shape::Object(&[
            opt("edge", Ty::Obj("Reference"), "The boundary edge of the surface that changes. Absent: the feature fails."),
            opt("target", Ty::Obj("Reference"), "The boundary edge met. Absent: the feature fails."),
            opt("order", Ty::Obj("FfOrder"), "The continuity made. Default `\"G2\"`."),
            opt("keep_opposite", Ty::Bool, "The opposite boundary keeps its rows of points. Default `true`."),
            opt("project_ends", Ty::Bool, "The edge's corners are projected onto the target's boundary and only the stretch between them is met. Default `false`."),
            opt("edge2", Ty::Obj("Reference"), "Another boundary of the same surface that meets `target2`; both or neither. Opposite boundaries keep each other's rows."),
            opt("target2", Ty::Obj("Reference"), "The boundary `edge2` meets."),
            opt("order2", Ty::Obj("FfOrder"), "The order of the second side, `G3` not. Absent: `order`."),
            opt("more", Ty::Arr(&Ty::Obj("MatchSide")), "The third and fourth side. Default empty."),
            opt("depth", Ty::Uint, "Rows of control points that may move at a side, its own included (parameter `Depth`). Absent: all."),
            opt("tension", Ty::Num, "How far the surface runs on the way of its target, times as by itself, 0.3 to 3 (parameter `Tension`). Default 1."),
            opt("both", Ty::Bool, "The surface of `target` changes too and both meet half the way; one side only. The result has two faces, `Side.1` and `Side.2`. Default `false`."),
        ]),
    },
    TypeDef {
        name: "MatchSide",
        doc: "A further side of a Match Surface.",
        shape: Shape::Object(&[
            opt("edge", Ty::Obj("Reference"), "Another boundary of the same surface."),
            opt("target", Ty::Obj("Reference"), "What it meets, as the first side's."),
            opt("order", Ty::Obj("FfOrder"), "Its order, `G3` not. Absent: that of the first side."),
        ]),
    },
];
