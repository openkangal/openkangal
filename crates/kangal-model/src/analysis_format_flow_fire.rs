// SPDX-License-Identifier: AGPL-3.0-or-later
//! The types of a fuel that burns in a flow (docs/design/burning.md).

use crate::format::{f, opt, req, unit, Shape, Ty, TypeDef};

pub(super) const FIRE: TypeDef = TypeDef {
    name: "FlowFire",
    doc: "A gaseous fuel that burns in a flow of air. The `share` of what enters is the stream of fuel.",
    shape: Shape::Object(&[
        req("fuel", Ty::Obj("FlowFuel"), "What burns."),
        req(
            "by",
            Ty::Obj("BurnsBy"),
            "How fast. `OneStep` only of `Methane` and `Propane`, `TwoSteps` only of `Methane`.",
        ),
        req(
            "idle",
            Ty::Num,
            "Nitrogen in the stream of fuel, as a part of its mass, 0 to 0.95.",
        ),
        req("oxygen", Ty::Num, "Oxygen in the air by amount, 0.05 to 1."),
        opt(
            "shine",
            Ty::Num,
            "The part of the light of the gas its walls take up, 0.01 to 1. Absent: the gas gives off none.",
        ),
    ]),
};

pub(super) const FUEL: TypeDef = TypeDef {
    name: "FlowFuel",
    doc: "A fuel, as a gas.",
    shape: Shape::Choice(&[
        unit("Methane", "Natural gas is mostly this."),
        unit("Propane", "Propane."),
        unit("Hydrogen", "Hydrogen."),
        unit("Kerosene", "The vapour of kerosene, as one substance."),
    ]),
};

pub(super) const BY: TypeDef = TypeDef {
    name: "BurnsBy",
    doc: "How fast gases burn.",
    shape: Shape::Choice(&[
        unit("Mixing", "As soon as they are mixed."),
        unit(
            "OneStep",
            "No faster than one reaction to carbon dioxide and water.",
        ),
        unit(
            "TwoSteps",
            "No faster than two reactions, the first to carbon monoxide.",
        ),
    ]),
};

pub(super) const VALUES: TypeDef = TypeDef {
    name: "FireValues",
    doc: "What came of a fuel that burns in a flow.",
    shape: Shape::Object(&[
        f(
            "fed",
            Ty::Num,
            true,
            "W",
            "The heat of the fuel that enters.",
        ),
        f("power", Ty::Num, true, "W", "What burning gives of it."),
        req(
            "unburnt",
            Ty::Num,
            "The fuel that leaves, as a part of that which enters.",
        ),
        req(
            "monoxide",
            Ty::Num,
            "Carbon monoxide in the dry gas that leaves, by amount.",
        ),
        req(
            "oxygen",
            Ty::Num,
            "Oxygen in the dry gas that leaves, by amount.",
        ),
        f("hottest", Ty::Num, true, "\u{b0}C", "The hottest gas."),
        f(
            "hottest_out",
            Ty::Num,
            true,
            "\u{b0}C",
            "The hottest gas that leaves.",
        ),
        f(
            "uneven",
            Ty::Num,
            true,
            "K",
            "How far what leaves is off its mean temperature on the average.",
        ),
    ]),
};
