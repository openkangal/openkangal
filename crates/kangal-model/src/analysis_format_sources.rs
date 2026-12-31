// SPDX-License-Identifier: AGPL-3.0-or-later
//! What studies are computed on, and the source cards of the study map, in
//! the description of the `.kanalysis` file (docs/design/study-map.md).

use crate::format::{opt, req, unit, value, Shape, Ty, TypeDef};

pub(super) const STUDY_BASE: TypeDef = TypeDef {
    name: "StudyBase",
    doc: "Something a study is computed on.",
    shape: Shape::Choice(&[
        unit("Geometry", "The bodies, with what joins them."),
        unit("Material", "The material."),
        unit("Mesh", "The mesh."),
    ]),
};

pub(super) const CARD: TypeDef = TypeDef {
    name: "SourceCard",
    doc: "A card of the study map with things that studies are computed on. Several can show the same.",
    shape: Shape::Object(&[
        req("id", Ty::Uint, "Its id."),
        opt("place", Ty::Arr(&Ty::Num), "Where it stands on the map: two numbers, right and down. Absent: left of all others."),
        req("rows", Ty::Arr(&Ty::Obj("SourceRow")), "What is on it."),
    ]),
};

pub(super) const ROW: TypeDef = TypeDef {
    name: "SourceRow",
    doc: "One thing on a source card.",
    shape: Shape::Object(&[
        req("what", Ty::Obj("Source"), "What it is."),
        opt("to", Ty::Arr(&Ty::Uint), "The ids of the studies whose wires leave from here, where several cards show the same. Default: none; a study that no card names is wired from the first card that shows what it uses."),
    ]),
};

pub(super) const BASE: TypeDef = TypeDef {
    name: "Source",
    doc: "What a study can be computed on.",
    shape: Shape::Choice(&[
        unit("Geometry", "What is analysed."),
        value(
            "Material",
            Ty::Any,
            "The id of a material of the analysis, or `null`: the materials of the parts.",
        ),
        value("Mesh", Ty::Uint, "The id of a mesh."),
    ]),
};
