// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values that differ from place to place in the description of the
//! `.kanalysis` format.

use crate::format::{f, fields, opt, req, unit, value, Shape, Ty, TypeDef};

const VEC3: Ty = Ty::Arr(&Ty::Num);

pub(super) const VARIES: TypeDef = TypeDef {
    name: "Varies",
    doc: "A value for each place of the part as drawn.",
    shape: Shape::Object(&[
        req("by", Ty::Obj("VariesBy"), "Where the values come from."),
        opt("axes", Ty::Obj("PointAxes"), "The directions places are told along. Default: `Part`."),
        f("at", VEC3, false, "mm", "The point they are counted from. Absent: the origin of the part."),
        opt("sums", Ty::Arr(&Ty::Num), "Of a pressure: six numbers, the force in N and the moment about that point in N·m, along the directions, that it has to come to. A reader changes the values as little as it can for that. Absent: what the values give."),
    ]),
};

pub(super) const BY: TypeDef = TypeDef {
    name: "VariesBy",
    doc: "Where values that differ from place to place come from.",
    shape: Shape::Choice(&[
        value("Formula", Ty::Str, "A formula in the language of the parameters. It may name `x`, `y`, `z` (the place), `r` (how far it is from the third direction through the point), all lengths, and `angle` (the way round that direction, from the first one)."),
        fields("Points", &[
            req("rows", Ty::Arr(&Ty::Arr(&Ty::Num)), "Rows of four: the place, mm, and the value there. At least one, at most 100000."),
            opt("between", Ty::Obj("Spreading"), "How values go on between them. Default: `Distance`."),
            opt("beyond", Ty::Obj("OffPoints"), "What holds where none of them is near. Default: `Refused`."),
        ], "Values at points."),
    ]),
};

pub(super) const SPREADING: TypeDef = TypeDef {
    name: "Spreading",
    doc: "How values go on between points.",
    shape: Shape::Choice(&[
        unit("Nearest", "That of the nearest one."),
        unit("Distance", "A mean of those around, the nearer the more."),
        unit(
            "Linear",
            "Straight, in triangles between points of one plane.",
        ),
        unit("Smooth", "A smooth surface through all of them."),
    ]),
};

pub(super) const BEYOND: TypeDef = TypeDef {
    name: "OffPoints",
    doc: "What holds farther from every point than twice what the points are apart, or outside their triangles.",
    shape: Shape::Choice(&[
        unit("Refused", "Nothing: the study is not computed."),
        unit("Nearest", "The value of the nearest point."),
        unit("Nothing", "0."),
    ]),
};
