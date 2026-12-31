// SPDX-License-Identifier: AGPL-3.0-or-later
//! The types of the kinds of study that are only described
//! (docs/patterns/study-kinds.md). Which forms there are, and what each
//! setting and number of theirs is, stands in `analysis/forms/`.

use crate::format::{opt, req, unit, Field, Shape, Ty, TypeDef};

const SETTINGS: Field = opt("settings", Ty::Map(&Ty::Any), "By their names: a number, `true` or `false`, or the name of what is chosen. A reader refuses a name or a value it does not know. What is not said is as usual.");

pub(super) const STUDY: TypeDef = TypeDef {
    name: "StudyForm",
    doc: "A kind of study that is described by a form.",
    shape: Shape::Object(&[
        req("form", Ty::Str, "The name of the form (`bladed_wheel`). A reader that does not know it refuses the file."),
        SETTINGS,
    ]),
};

pub(super) const ENTRY: TypeDef = TypeDef {
    name: "EntrySettings",
    doc: "The settings of one line of the list a kind of study asks for.",
    shape: Shape::Object(&[
        req(
            "of",
            Ty::Str,
            "What the line is about; of a mechanism the id of the joint in its product.",
        ),
        req(
            "set",
            Ty::Map(&Ty::Any),
            "The settings that are not as usual, by their names as in `StudyForm`.",
        ),
    ]),
};

pub(super) const LOAD: TypeDef = TypeDef {
    name: "LoadForm",
    doc: "A load that is described by a form.",
    shape: Shape::Object(&[
        req("form", Ty::Str, "The name of the form (`sector_cuts`). A reader that does not know it refuses the file."),
        SETTINGS,
    ]),
};

pub(super) const SAID: TypeDef = TypeDef {
    name: "Said",
    doc: "A sentence about a result.",
    shape: Shape::Object(&[
        req("weight", Ty::Obj("Weight"), "How much it weighs."),
        req("text", Ty::Str, "In words."),
    ]),
};

pub(super) const WEIGHT: TypeDef = TypeDef {
    name: "Weight",
    doc: "How much a sentence weighs.",
    shape: Shape::Choice(&[
        unit("Good", "All is well."),
        unit("Note", "To know."),
        unit("Warning", "To look at."),
        unit("Critical", "It must not stay so."),
    ]),
};

/// The numbers that come out.
pub(super) const VALUES: &[Field] = &[
    req("form", Ty::Str, "The name of the form of the study."),
    req("numbers", Ty::Map(&Ty::Arr(&Ty::Num)), "By their names, each a list; most have one number."),
    opt("tables", Ty::Map(&Ty::Arr(&Ty::Arr(&Ty::Either(&[Ty::Num, Ty::Str])))), "By their names, each a list of rows. Default: none."),
    opt("charts", Ty::Map(&Ty::Arr(&Ty::Arr(&Ty::Any))), "By their names, each a list of lines: a pair of the name of the line in words and its points `[x, y]`. Default: none."),
    opt("said", Ty::Arr(&Ty::Obj("Said")), "What it means, the most important first. Default: nothing."),
    opt("step", Ty::Uint, "The step a picture shows first, counted from 0. Default: 0."),
    opt("body", Ty::Obj("StoredGrid"), "The surface of a body that was worked out. Absent: none, or it was too large to be kept."),
];

pub(super) const GRID: TypeDef = TypeDef {
    name: "StoredGrid",
    doc: "A voxel grid, in the coordinates of the part, as a part file keeps one (docs/format/kpart.md).",
    shape: Shape::Object(&[
        req("kind", Ty::Obj("GridKind"), "What its numbers are."),
        req("data", Ty::Str, "Its bytes, base64 (RFC 4648, padded): distances in the form `OXVG`, a field in the form `OXVF`; at most 48 MB before base64."),
    ]),
};

pub(super) const GRID_KIND: TypeDef = TypeDef {
    name: "GridKind",
    doc: "What the numbers of a voxel grid are.",
    shape: Shape::Choice(&[
        unit(
            "Distance",
            "Signed distances from a surface in mm, below zero inside.",
        ),
        unit("Field", "A number at every place."),
    ]),
};
