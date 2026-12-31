// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of the description of the `.kproduct` file (product_format.rs)
//! that says what a weld is (docs/design/welds.md).

use crate::format::{fields, opt, req, unit, value, Shape, Ty, TypeDef};

pub(crate) const WELD: TypeDef = TypeDef {
    name: "Weld",
    doc: "A weld between two parts of a product. It stands for metal, not for a body: a reader that shows none loses its mass only.",
    shape: Shape::Object(&[
        req("id", Ty::Uint, "Unique among the ids of the product."),
        req("number", Ty::Uint, "What a drawing, a list and a study call it by, from 1. Never used again for another weld of the product."),
        req("name", Ty::Str, "`Weld.1`, ..."),
        req("sides", Ty::Arr(&Ty::Arr(&Ty::Obj("ElementRef"))), "Two lists: the faces of the first part and those of the second. It runs along the edges of one side that lie on the other; a butt weld between the end faces of two plates."),
        opt("edges", Ty::Arr(&Ty::Obj("ElementRef")), "The edges a fillet runs along, of either part. Default: none, they are found from `sides`."),
        req("bead", Ty::Obj("WeldBead"), "Its kind and its size."),
        opt("start", Ty::Num, "Left free at its start, mm; not of a closed line. Default: 0."),
        opt("end", Ty::Num, "Left free at its end, mm. Default: 0."),
        opt("pieces", Ty::Obj("WeldPieces"), "It is made in pieces. Absent: all along."),
        opt("on_site", Ty::Bool, "Made where the thing is put up. Default: false."),
        opt("process", Ty::Str, "The process (`135`). Only said. Default: none."),
        opt("quality", Ty::Str, "The quality asked for. Only said. Default: none."),
        opt("density", Ty::Num, "Of the filler, kg/m³. Default: 7850."),
    ]),
};

pub(crate) const BEAD: TypeDef = TypeDef {
    name: "WeldBead",
    doc: "The metal of a weld across its line.",
    shape: Shape::Choice(&[
        fields(
            "Fillet",
            &[
                req("size", Ty::Obj("WeldSize"), "How large."),
                opt(
                    "raised",
                    Ty::Num,
                    "How far its face bulges out, mm. Default: 0, flat.",
                ),
            ],
            "In the corner between two faces.",
        ),
        fields(
            "Butt",
            &[
                opt(
                    "groove",
                    Ty::Obj("WeldGroove"),
                    "How the edges are prepared. Default: `Square`.",
                ),
                req("gap", Ty::Num, "Between the plates, mm."),
                opt(
                    "land",
                    Ty::Num,
                    "The blunt part of the edge, mm. Default: 0.",
                ),
                opt(
                    "angle",
                    Ty::Num,
                    "Of a V the whole angle, else that of one plate, rad. Default: 0.",
                ),
                opt(
                    "radius",
                    Ty::Num,
                    "Of the root of a J or U, mm. Default: 0.",
                ),
                opt(
                    "depth",
                    Ty::Num,
                    "How deep it holds, mm. Absent: through the plate.",
                ),
            ],
            "Between the ends of two plates, flush with their faces.",
        ),
    ]),
};

pub(crate) const SIZE: TypeDef = TypeDef {
    name: "WeldSize",
    doc: "The size of a fillet, mm. Throat and leg are not the same: in a right corner a throat of 5 has legs of 7.07.",
    shape: Shape::Choice(&[
        value("Throat", Ty::Num, "The height of its triangle, `a`."),
        value("Leg", Ty::Num, "Along both faces, `z`."),
        value("Legs", Ty::Vec2, "Along the face of the first part and along that of the second."),
    ]),
};

pub(crate) const GROOVE: TypeDef = TypeDef {
    name: "WeldGroove",
    doc: "How the ends of two plates are prepared.",
    shape: Shape::Choice(&[
        unit("Square", "As they are cut."),
        unit("V", "Both bevelled."),
        unit("DoubleV", "Both from both sides, the land in the middle."),
        unit("HalfV", "One bevelled."),
        unit("J", "One with a round root."),
        unit("U", "Both with a round root."),
    ]),
};

pub(crate) const PIECES: TypeDef = TypeDef {
    name: "WeldPieces",
    doc: "A weld in pieces. What is left over is shared by both ends; along a closed line the gaps grow instead.",
    shape: Shape::Object(&[
        req("length", Ty::Num, "Of one piece, mm."),
        req("gap", Ty::Num, "From the end of one to the start of the next, mm."),
    ]),
};
