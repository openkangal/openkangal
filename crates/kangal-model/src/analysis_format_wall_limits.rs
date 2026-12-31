// SPDX-License-Identifier: AGPL-3.0-or-later
//! Types of the `.kanalysis` format for walls held against limits
//! (docs/design/wall-limits.md).

use crate::format::{f, opt, req, Shape, Ty, TypeDef};

const POINT: Ty = Ty::Arr(&Ty::Num);

pub(super) const LIMITS: TypeDef = TypeDef {
    name: "WallLimits",
    doc: "Lines through walls whose stresses are held against the limits of a file.",
    shape: Shape::Object(&[
        req(
            "rules",
            Ty::Str,
            "The text of the file with the limits, itself JSON (docs/design/wall-limits.md).",
        ),
        opt(
            "case",
            Ty::Str,
            "The kind of case, one of those of the file. Default: empty, for a file without cases.",
        ),
        req("lines", Ty::Arr(&Ty::Obj("WallLine")), "The lines, 200 at most."),
        req(
            "loads",
            Ty::Arr(&Ty::Obj("WallLoad")),
            "The static and combined studies that go into the sums.",
        ),
        opt(
            "system",
            Ty::Obj("SystemAxes"),
            "With `about`: the wall is one of a body of revolution about this axis. Absent: it is not.",
        ),
        opt(
            "never_empty",
            Ty::Bool,
            "The state without loads is not among those a range is taken over. Default: false.",
        ),
    ]),
};

pub(super) const LINE: TypeDef = TypeDef {
    name: "WallLine",
    doc: "A straight line from one side of a wall to the other.",
    shape: Shape::Object(&[
        f(
            "ends",
            Ty::Arr(&POINT),
            true,
            "mm",
            "Its two ends, x, y and z of each, on the part as designed.",
        ),
        opt(
            "at_change",
            Ty::Bool,
            "It stands at a change of shape. Default: false.",
        ),
    ]),
};

pub(super) const LOAD: TypeDef = TypeDef {
    name: "WallLoad",
    doc: "A study that goes into the sums of a check of walls.",
    shape: Shape::Object(&[
        req("study", Ty::Uint, "The id of the study."),
        opt(
            "group",
            Ty::Str,
            "The name the sums of the file have for it. Default: empty, the name of the study.",
        ),
        opt(
            "secondary",
            Ty::Bool,
            "Its loads are warmth or ways that are forced. Default: false.",
        ),
    ]),
};
