// SPDX-License-Identifier: AGPL-3.0-or-later
//! The types of the ice a cloud leaves on bodies in a stream (docs/design/flow-ice.md).

use crate::format::{f, opt, req, Shape, Ty, TypeDef};

pub(super) const CLOUD: TypeDef = TypeDef {
    name: "FlowIce",
    doc: "The cloud of cold drops a stream carries, and what is asked of its ice.",
    shape: Shape::Object(&[
        f("diameter", Ty::Num, true, "\u{b5}m", "Half of the water is in smaller drops; above 0."),
        opt("evenness", Ty::Num, "The drops differ in size, after Rosin and Rammler: the larger, the more alike, 0.3 to 20. Absent: all are alike."),
        f("water", Ty::Num, true, "g/m\u{b3}", "Liquid water in the air; above 0."),
        req("moist", Ty::Num, "Vapour in the air, as a part of what it takes over water, 0 to 1."),
        f("minutes", Ty::Num, true, "min", "How long it lasts; above 0."),
        opt("shots", Ty::Uint, "The shape is renewed after each, 1 to 20. Default: 1."),
        f("nose", Ty::Num, false, "mm", "The exchange of heat on what faces the stream is that at the front line of a round nose of this diameter; above 0. Absent: that of the flow."),
        f("body_at", Ty::Num, false, "\u{b0}C", "The bodies are kept so cold; below 0. Absent: they take no heat."),
    ]),
};

pub(super) const VALUES: TypeDef = TypeDef {
    name: "IceValues",
    doc: "The ice a cloud leaves on the bodies of a stream, in the whole time.",
    shape: Shape::Object(&[
        f("lands", Ty::Num, true, "kg", "Water that strikes."),
        f("ice", Ty::Num, true, "kg", "What of it freezes."),
        f("dries", Ty::Num, true, "kg", "What of it dries."),
        f("stays", Ty::Num, true, "kg", "What comes to places it does not leave, still liquid."),
        req("share", Ty::Num, "What strikes the clean bodies over what flies towards them."),
        req("largest_share", Ty::Num, "The same of the place that catches most."),
        f("thickest", Ty::Num, true, "mm", "The ice where it is thickest."),
        f("at", Ty::Arr(&Ty::Num), true, "mm", "That place."),
        f("heat", Ty::Num, false, "W", "Of the heated faces."),
        f("coldest", Ty::Num, false, "\u{b0}C", "Their coldest place."),
        f("force", Ty::Arr(&Ty::Num), false, "N", "On the bodies with the ice of all shots but the last, along X, Y and Z. Absent: there was one shot."),
    ]),
};
