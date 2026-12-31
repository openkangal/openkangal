// SPDX-License-Identifier: AGPL-3.0-or-later
//! Limits of mesh quality in the description of the `.kanalysis` file
//! (docs/design/mesh-quality.md, "Own limits").

use crate::format::{opt, req, Shape, Ty, TypeDef};

pub(super) const LIMIT: TypeDef = TypeDef {
    name: "OwnLimit",
    doc: "From which value of a measure of quality an element counts as doubtful, and from which as bad.",
    shape: Shape::Object(&[
        req("measure", Ty::Str, "`smallest_angle` and `largest_angle` (between two sides, degrees), `aspect_ratio`, `shape`, `scaled_jacobian`, `volume` (mm³), `edge_ratio`, `condition`, `edge_to_volume`, `corner_jacobian`, `size_jump` or `middle_offset`. One that is not known is kept."),
        opt("doubtful", Ty::Num, "Doubtful from here on. Absent: none is."),
        opt("bad", Ty::Num, "Bad from here on, on the same side as `doubtful` or further. Absent: none is."),
    ]),
};
