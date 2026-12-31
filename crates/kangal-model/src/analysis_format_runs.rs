// SPDX-License-Identifier: AGPL-3.0-or-later
//! The computations of a study in the description of the `.kanalysis` file
//! (docs/design/analysis-results-kept.md, "Over the computations").

use crate::format::{req, Shape, Ty, TypeDef};

pub(super) const RUN: TypeDef = TypeDef {
    name: "StudyRun",
    doc: "The numbers of one computation of a study. They tell how the values went; they say nothing of the part as it is now.",
    shape: Shape::Object(&[
        req("number", Ty::Uint, "Counted from 1. It stays when others are forgotten."),
        req("stamp", Ty::Str, "The stamp of its solution."),
        req("nodes", Ty::Uint, "The number of nodes."),
        req("elements", Ty::Uint, "The number of elements."),
        req("numbers", Ty::Map(&Ty::Arr(&Ty::Num)), "The values by the ids of what the kind of the study gives, such as `max_von_mises`, in the unit each is held in; `mass` in kg and `safety`, the yield strength over the largest stress, beside them. One value, or a list of 12 at most."),
    ]),
};
