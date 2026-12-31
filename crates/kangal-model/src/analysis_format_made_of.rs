// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of the description of the `.kanalysis` file
//! (analysis_format.rs) that says what a solution was computed from.

use crate::format::{opt, req, unit, Shape, Ty, TypeDef};

pub(super) const MADE_OF: TypeDef = TypeDef {
    name: "MadeOf",
    doc: "One of the things a solution was computed from, as it was then. Two stand for the same thing when `what` and `item` are the same.",
    shape: Shape::Object(&[
        req("what", Ty::Obj("MadeKind"), "What it is."),
        opt("item", Ty::Uint, "The id of the body, restraint, load, connection or study it is, or of the body whose material or mesh it is. Absent: there is one of its kind."),
        req("name", Ty::Str, "What it was called."),
        req("print", Ty::Str, "All that counts of it, as a hash (section 3). It is compared with one worked out in the same way, never read."),
        opt("value", Ty::Str, "Its main value in words, for people (`100 N`). Default: it has none."),
    ]),
};

pub(super) const MADE_KIND: TypeDef = TypeDef {
    name: "MadeKind",
    doc: "What one of the things a solution was computed from is.",
    shape: Shape::Choice(&[
        unit(
            "Geometry",
            "The analysed part, or one body of several with its place.",
        ),
        unit("Material", "The values of the material that count."),
        unit("Mesh", "The settings of the mesh."),
        unit("Restraint", "A restraint."),
        unit("Load", "A load."),
        unit("Connection", "A connection between bodies."),
        unit("Settings", "The settings of the study itself."),
        unit("Input", "The result of another study, whose id `item` is."),
    ]),
};
