// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of the description of the `.kproduct` file (product_format.rs)
//! that says what the picture of a held cut is (docs/design/assembly.md, "Held
//! sections").

use crate::format::{opt, req, unit, Shape, Ty, TypeDef};

pub(crate) const HELD: TypeDef = TypeDef {
    name: "HeldCut",
    doc: "The picture of a cut that does not follow its plane and the parts.",
    shape: Shape::Object(&[
        req("renewal", Ty::Obj("CutRenewal"), "When it is made anew."),
        req(
            "planes",
            Ty::Arr(&Ty::Obj("HeldPlane")),
            "What each plane cut when it was made.",
        ),
    ]),
};

pub(crate) const RENEWAL: TypeDef = TypeDef {
    name: "CutRenewal",
    doc: "When the picture of a cut is made anew.",
    shape: Shape::Choice(&[
        unit("Follows", "At every change: no picture is kept."),
        unit(
            "OnClick",
            "When asked; a program says when it is out of date.",
        ),
        unit("Held", "When asked; it is not compared with the product."),
    ]),
};

pub(crate) const PLANE: TypeDef = TypeDef {
    name: "HeldPlane",
    doc: "What one plane cut.",
    shape: Shape::Object(&[
        req("at", Ty::Num, "Where it stood along its direction, mm."),
        req(
            "origin",
            Ty::Vec3,
            "The origin of its coordinates, mm, in the frame of the product.",
        ),
        req("x", Ty::Vec3, "Its first direction, unit."),
        req("y", Ty::Vec3, "Its second direction, unit."),
        opt(
            "bodies",
            Ty::Arr(&Ty::Obj("HeldBody")),
            "The bodies it met. Default: none.",
        ),
    ]),
};

pub(crate) const BODY: TypeDef = TypeDef {
    name: "HeldBody",
    doc: "The faces cut out of one body.",
    shape: Shape::Object(&[
        req("body", Ty::Uint, "The number of the body in the view of the product: its component and its place in it."),
        req("faces", Ty::Arr(&Ty::Arr(&Ty::Arr(&Ty::Vec2))), "For each face its outline and then its holes, each the corners of a closed line in the coordinates of the plane, mm."),
    ]),
};
