// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hand calculations in the description of the `.kanalysis` file
//! (docs/design/hand-calculation.md).

use crate::format::{opt, req, Shape, Ty, TypeDef};

pub(super) const CHECK: TypeDef = TypeDef {
    name: "HandCheck",
    doc: "A simple calculation a study is held against. The numbers of both are not written: they are worked out when they are shown.",
    shape: Shape::Object(&[
        req("id", Ty::Uint, "Its id."),
        req("name", Ty::Str, "Its name in the tree (`Hand Calculation.1`)."),
        req("study", Ty::Uint, "The id of the study."),
        req("formula", Ty::Str, "The id of the formula: `bar`, `beam`, `beam_frequency`, `shaft`, `round_plate`, `rectangular_plate`, `hole`, `cylinder`, `press_fit`, `spinning`, `bolt`, `column`, `ball` or `one_mass`. One that is not known is kept."),
        opt("typed", Ty::Map(&Ty::Num), "The inputs the user typed, by their ids: mm, N, N·m, MPa, turns per minute, kg, kg/m³, N/mm, or the number of a choice from 0. The others are proposed from the part and the study. Default: none."),
        opt("at", Ty::Arr(&Ty::Num), "Where the study is read: x, y, z in mm. Absent: its largest value."),
    ]),
};
