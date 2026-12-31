// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Standard Part feature in the file (docs/design/standard-parts.md).

use super::super::{f, opt, req, unit, Shape, Ty, TypeDef};
use super::NUM;

pub(super) const STANDARD_PART: &[TypeDef] = &[
    TypeDef {
        name: "StandardPart",
        doc: "A part of the standard library, made again from its choice and added to the body. Its faces are `Side` with the number the family gives them, the same for every size.",
        shape: Shape::Object(&[
            req("choice", Ty::Obj("StandardChoice"), "Which part it is."),
            opt("plane", Ty::Obj("Reference"), "The plane it sits on; its axis is the normal. Absent: square to `axis` through its origin, else the XY plane."),
            opt("axis", Ty::Obj("Reference"), "A point, a line or a round face its axis passes through. Absent: the point of the plane closest to the origin."),
            opt("reversed", Ty::Bool, "The part is turned over. Absent: `false`."),
            f("turn", Ty::Num, false, "rad", "Turned about its axis from the x of the plane, counter-clockwise seen from its head (parameter `Turn`). Absent: 0."),
        ]),
    },
    TypeDef {
        name: "StandardChoice",
        doc: "What was chosen in the library of standard parts.",
        shape: Shape::Object(&[
            req("family", Ty::Str, "Id of the family (`hexagon_screw`)."),
            opt("size", Ty::Str, "The size as the family writes it (`M8`, `6204`); the parameter `Size` is its number (8, and 20 for the shaft of the bearing). Absent: the family has none."),
            opt("length", Ty::Num, "Length in mm (parameter `Length`). Absent: the part has no length of its own."),
            opt("class", Ty::Str, "Property class or material (`8.8`). Absent: the usual one."),
            opt("thread", Ty::Obj("StandardThread"), "How the thread is shown. Absent: `cosmetic`."),
            opt("values", Ty::Map(NUM), "The values the family leaves free (`wire` of a spring), lengths in mm."),
        ]),
    },
    TypeDef {
        name: "StandardThread",
        doc: "How the thread of a standard part is shown.",
        shape: Shape::Choice(&[
            unit("cosmetic", "A plain cylinder."),
            unit("modelled", "The grooves of a thread, or the teeth of a gear, themselves."),
        ]),
    },
];
