// SPDX-License-Identifier: AGPL-3.0-or-later
//! Study templates in the description of the `.kanalysis` file
//! (docs/design/study-projects.md).

use crate::format::{opt, req, Shape, Ty, TypeDef};

pub(super) const TEMPLATE: TypeDef = TypeDef {
    name: "StudyTemplate",
    doc: "Studies kept to be used again: a copy with what they need, and the values whoever uses it is asked for.",
    shape: Shape::Object(&[
        req("name", Ty::Str, "Its name, not empty."),
        opt("comment", Ty::Str, "What it is for. Default: empty."),
        opt("part", Ty::Str, "The permanent `id` of the part or product whose faces its conditions stand on. In an analysis of another one they come without faces. Absent: of none."),
        req("chain", Ty::Obj("StudyChain"), "The studies and what they need."),
        opt("asked", Ty::Arr(&Ty::Obj("Asked")), "The values it asks for, in the order of the form. Default: none."),
    ]),
};

pub(super) const CHAIN: TypeDef = TypeDef {
    name: "StudyChain",
    doc: "The studies of a template. Its ids are its own: they have nothing to do with those of the analysis around it.",
    shape: Shape::Object(&[
        opt("bodies", Ty::Arr(&Ty::Obj("AnalysedBody")), "The bodies the studies can name, without mesh and material. Default: none."),
        opt("groups", Ty::Arr(&Ty::Obj("FaceGroup")), "The named faces the conditions stand on. Default: none."),
        opt("materials", Ty::Arr(&Ty::Obj("OwnMaterial")), "The materials of the studies. Default: none, the part's count."),
        opt("temperature", Ty::Num, "The temperature in °C the values of the materials were taken at. Default: room temperature."),
        req("meshes", Ty::Arr(&Ty::Obj("Mesh")), "The meshes; at least one."),
        req("studies", Ty::Arr(&Ty::Obj("Study")), "The studies, at least one, without solutions."),
        req("next_id", Ty::Uint, "Greater than every id in the chain."),
        opt("counters", Ty::Map(&Ty::Uint), "Per base name, how many were made. Default: none."),
    ]),
};

pub(super) const ASKED: TypeDef = TypeDef {
    name: "Asked",
    doc: "A value a template asks for.",
    shape: Shape::Object(&[
        req("name", Ty::Str, "What the form calls it."),
        req("study", Ty::Uint, "The id of its study in the chain."),
        opt("item", Ty::Uint, "The id of the restraint or load of that study it belongs to, or of its mesh. Absent: it is a setting of the study."),
        req("path", Ty::Str, "Where it stands in it: the names of the members that lead to it with points between, such as `Rotation.speed` or `size`."),
        opt("least", Ty::Num, "The least the form takes, as the value is kept. Absent: no limit."),
        opt("most", Ty::Num, "The most, not below `least`. Absent: no limit."),
    ]),
};
