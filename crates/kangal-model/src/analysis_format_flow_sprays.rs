// SPDX-License-Identifier: AGPL-3.0-or-later
//! The types of what the grains and drops of a flow do beside flying
//! (docs/design/flow-sprays.md).

use crate::format::{f, opt, req, unit, value, Shape, Ty, TypeDef};

pub(super) const ACTS: TypeDef = TypeDef {
    name: "GrainActs",
    doc: "What the grains of a flow do beside flying.",
    shape: Shape::Object(&[
        f("amount", Ty::Num, true, "kg/kg", "So much of them for each kg of fluid that enters; above 0. A load `spray_nozzle` tells its own amount."),
        req("pushes", Ty::Bool, "The flow feels them."),
        f("capacity", Ty::Num, true, "J/(kg\u{b7}K)", "Heat a solid grain holds; above 0."),
        opt("wear", Ty::Obj("GrainWear"), "They eat the walls away. Absent: not told."),
        opt("drops", Ty::Obj("GrainDrops"), "They are drops. Absent: they are solid."),
    ]),
};

pub(super) const WEAR: TypeDef = TypeDef {
    name: "GrainWear",
    doc: "What a wall struck by hard grains is like.",
    shape: Shape::Object(&[
        f("hardness", Ty::Num, true, "GPa", "After Vickers; above 0."),
        req(
            "constant",
            Ty::Num,
            "Of the pair of materials; above 0. With 1 the wear is told for each unit of it.",
        ),
    ]),
};

pub(super) const DROPS: TypeDef = TypeDef {
    name: "GrainDrops",
    doc: "What drops in a flow do.",
    shape: Shape::Object(&[
        req("liquid", Ty::Obj("DropLiquid"), "What they are of."),
        req("dries", Ty::Bool, "They dry and boil; the flow then has heat."),
        req("breaks", Ty::Bool, "Fast gas breaks them."),
        opt("joins", Ty::Num, "Two that meet below this Weber number are one after; above 0. Absent: they do not meet."),
    ]),
};

pub(super) const LIQUID: TypeDef = TypeDef {
    name: "DropLiquid",
    doc: "The liquid of drops.",
    shape: Shape::Choice(&[
        unit("Water", "Water near 25 \u{b0}C."),
        value("Own", Ty::Obj("OwnLiquid"), "Its values as typed."),
    ]),
};

pub(super) const OWN_LIQUID: TypeDef = TypeDef {
    name: "OwnLiquid",
    doc: "A liquid of one kind; all but `boils_at` above 0.",
    shape: Shape::Object(&[
        f("viscosity", Ty::Num, true, "Pa\u{b7}s", "Of the liquid."),
        f("tension", Ty::Num, true, "N/m", "Of its surface."),
        f(
            "heat_capacity",
            Ty::Num,
            true,
            "J/(kg\u{b7}K)",
            "Of the liquid.",
        ),
        f("latent", Ty::Num, true, "J/kg", "Heat of evaporation."),
        f("boils_at", Ty::Num, true, "\u{b0}C", "At one atmosphere."),
        f("molar_mass", Ty::Num, true, "g/mol", "Of its vapour."),
        f(
            "vapour_capacity",
            Ty::Num,
            true,
            "J/(kg\u{b7}K)",
            "Heat its vapour holds.",
        ),
        f(
            "spreads",
            Ty::Num,
            true,
            "m\u{b2}/s",
            "How fast its vapour spreads in the gas.",
        ),
    ]),
};

pub(super) const DONE: TypeDef = TypeDef {
    name: "GrainsDone",
    doc: "What the grains or drops of a flow do, for each second of it.",
    shape: Shape::Object(&[
        f("amount", Ty::Num, true, "kg/s", "How much flies in."),
        f(
            "push",
            Ty::Arr(&Ty::Num),
            true,
            "N",
            "On the flow, along X, Y and Z.",
        ),
        f("heat", Ty::Num, true, "W", "Into the flow."),
        f("vapour", Ty::Num, true, "kg/s", "Into the flow."),
        f(
            "mean_left",
            Ty::Num,
            false,
            "\u{b5}m",
            "The drop with the mean of volume over skin of those that leave.",
        ),
        opt("worn", Ty::Obj("GrainWorn"), "What they eat off the walls."),
        opt(
            "film",
            Ty::Obj("DropFilm"),
            "The film drops leave on walls.",
        ),
    ]),
};

pub(super) const WORN: TypeDef = TypeDef {
    name: "GrainWorn",
    doc: "What grains eat off the walls of a flow in 1000 hours.",
    shape: Shape::Object(&[
        f("volume", Ty::Num, true, "mm\u{b3}", "Of all walls."),
        f("deepest", Ty::Num, true, "mm", "Where it is worst."),
        f("at", Ty::Arr(&Ty::Num), true, "mm", "That place."),
        f(
            "hardness",
            Ty::Num,
            true,
            "GPa",
            "Of the wall it holds for.",
        ),
    ]),
};

pub(super) const FILM: TypeDef = TypeDef {
    name: "DropFilm",
    doc: "The film drops leave on walls.",
    shape: Shape::Object(&[
        f("lands", Ty::Num, true, "kg/s", "On walls that are wetted."),
        f(
            "gathers",
            Ty::Num,
            true,
            "kg/s",
            "Where no way leads on: at edges, ends and flat floors.",
        ),
        f(
            "thickest",
            Ty::Num,
            true,
            "mm",
            "The film where it is thickest.",
        ),
        f(
            "fastest",
            Ty::Num,
            true,
            "m/s",
            "The mean over its thickness where it runs fastest.",
        ),
    ]),
};
