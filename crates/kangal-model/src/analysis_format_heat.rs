// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parts of a `.kanalysis` file about loads of heat and electric
//! currents (docs/design/heat.md, "In the window").

use super::VEC3;
use crate::format::{f, opt, req, unit, Shape, Ty, TypeDef};

pub(super) const SEES: TypeDef = TypeDef {
    name: "Sees",
    doc: "What radiating faces see.",
    shape: Shape::Choice(&[
        unit("Surroundings", "Surroundings much larger than the part."),
        unit("EachOther", "Each other and all faces of the study with this setting, and the surroundings past them."),
        unit("Closed", "Each other only: together they close a space."),
    ]),
};

pub(super) const MOVING: TypeDef = TypeDef {
    name: "Moving",
    doc: "A spot of heat that moves, with a bell-shaped spread.",
    shape: Shape::Object(&[
        f(
            "power",
            Ty::Num,
            true,
            "W",
            "What the part takes in, 0 or more.",
        ),
        f(
            "radius",
            Ty::Num,
            true,
            "mm",
            "86 % of it lies within this radius; above 0.",
        ),
        f("speed", Ty::Num, true, "mm/s", "Above 0."),
        f(
            "begins",
            Ty::Num,
            true,
            "s",
            "When it sets off, 0 or more. Before that and after its end it gives no heat.",
        ),
        f(
            "from",
            VEC3,
            true,
            "mm",
            "Where its way starts, when no edges are picked for it.",
        ),
        f("to", VEC3, true, "mm", "Where that ends."),
    ]),
};

pub(super) const ELECTRIC: TypeDef = TypeDef {
    name: "ElectricValues",
    doc: "The current in the part; of a study over time that at its end.",
    shape: Shape::Object(&[
        req(
            "terminals",
            Ty::Arr(&Ty::Obj("TerminalValue")),
            "Where it goes in and out.",
        ),
        f("power", Ty::Num, true, "W", "The heat it makes."),
        f(
            "density",
            Ty::Num,
            true,
            "A/mm²",
            "The largest current density.",
        ),
        f("density_at", VEC3, true, "mm", "Where."),
        opt(
            "made",
            Ty::Num,
            "All the heat it made up to the end, J. Absent when steady.",
        ),
    ]),
};

pub(super) const TERMINAL: TypeDef = TypeDef {
    name: "TerminalValue",
    doc: "What happens at a load of voltage or current.",
    shape: Shape::Object(&[
        req("item", Ty::Uint, "The id of the load."),
        f("voltage", Ty::Num, true, "V", "The mean over its faces."),
        f("current", Ty::Num, true, "A", "Into the part."),
    ]),
};
