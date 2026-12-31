// SPDX-License-Identifier: AGPL-3.0-or-later
//! The slice of a study in the description of the `.kanalysis` format.

use crate::format::{opt, req, unit, Shape, Ty, TypeDef};

pub(super) const SLICE: TypeDef = TypeDef {
    name: "Slice",
    doc: "A slice that stands for the bodies: a cut across them, or half the section of a round one.",
    shape: Shape::Object(&[
        req("way", Ty::Obj("SliceWay"), "What the slice stands for."),
        req("toward", Ty::Arr(&Ty::Num), "Across the plane of the slice, of a round one along its axis: three numbers of any length, not all 0."),
        opt("point", Ty::Arr(&Ty::Num), "Of a round one: a point of its axis, mm. Default: the origin."),
        opt("off_middle", Ty::Num, "Of a flat one: how far its plane lies from the middle of what all bodies have in common, mm, along `toward`. Default: 0."),
        opt("depth", Ty::Num, "Of `FlatStrain` and `FlatEnds`: the length its loads are for, mm, above 0. Absent: as drawn."),
    ]),
};

pub(super) const WAY: TypeDef = TypeDef {
    name: "SliceWay",
    doc: "What a slice stands for.",
    shape: Shape::Choice(&[
        unit("FlatStress", "A thin plate: no stress across it."),
        unit(
            "FlatStrain",
            "A long body between ends that do not give: no strain across.",
        ),
        unit(
            "FlatEnds",
            "A long body whose ends stay flat, but move and tilt.",
        ),
        unit("Round", "All the way round an axis."),
    ]),
};
