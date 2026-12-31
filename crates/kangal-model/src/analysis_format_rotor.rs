// SPDX-License-Identifier: AGPL-3.0-or-later
//! Types of the `.kanalysis` format that only a rotor case has
//! (docs/design/rotor-dynamics.md, shaft-line-twisting.md).

use crate::format::{f, opt, req, unit, Shape, Ty, TypeDef};

pub(super) const TWIST: TypeDef = TypeDef {
    name: "TwistValues",
    doc: "How a shaft line twists.",
    shape: Shape::Object(&[
        f(
            "frequencies",
            Ty::Arr(&Ty::Num),
            true,
            "Hz",
            "Its natural frequencies, rising.",
        ),
        req(
            "orders",
            Ty::Arr(&Ty::Num),
            "How many times a turn it is driven, rising.",
        ),
        opt(
            "torques",
            Ty::Arr(&Ty::Obj("TorqueSwing")),
            "How far the torque swings in the shaft and in front of each disc of the machines. Absent: no torque drives it.",
        ),
    ]),
};

pub(super) const TORQUE: TypeDef = TypeDef {
    name: "TorqueSwing",
    doc: "The torque at one place of a shaft line, to each side of its mean.",
    shape: Shape::Object(&[
        req("name", Ty::Str, "What it goes through."),
        f(
            "running",
            Ty::Num,
            false,
            "N\u{b7}m",
            "At the running speed. Absent: that is not said.",
        ),
        f(
            "most",
            Ty::Num,
            true,
            "N\u{b7}m",
            "The most up to the highest speed.",
        ),
        f("at", Ty::Num, true, "1/min", "The speed that comes at."),
        f(
            "shear",
            Ty::Num,
            false,
            "MPa",
            "The largest shear stress that goes with it in the plain shaft. Absent for what is no shaft.",
        ),
        f(
            "over_speed",
            Ty::Arr(&Ty::Arr(&Ty::Num)),
            true,
            "1/min, N\u{b7}m",
            "Points `[speed, torque]`, by rising speed.",
        ),
    ]),
};

pub(super) const UNEVEN: TypeDef = TypeDef {
    name: "UnevenBearing",
    doc: "What a bearing does down when that is not what it does across. Across is a quarter turn on from down, the way the shaft turns.",
    shape: Shape::Object(&[
        req("down", Ty::Obj("DownAxis"), "Which axis goes down."),
        f("stiffness", Ty::Num, true, "N/mm", "Its stiffness down."),
        f("damping", Ty::Num, true, "N\u{b7}s/mm", "Its damping down."),
        f("coupled_stiffness", Ty::Arr(&Ty::Num), false, "N/mm", "The force down for a way across and the force across for a way down. Default: none."),
        f("coupled_damping", Ty::Arr(&Ty::Num), false, "N\u{b7}s/mm", "The same for speeds. Default: none."),
    ]),
};

pub(super) const DOWN: TypeDef = TypeDef {
    name: "DownAxis",
    doc: "The axis that goes down across a shaft.",
    shape: Shape::Choice(&[
        unit("X", "The x axis."),
        unit("Y", "The y axis."),
        unit("Z", "The z axis."),
    ]),
};

pub(super) const RANGE: TypeDef = TypeDef {
    name: "StiffnessRange",
    doc: "The stiffnesses the bearings of a rotor are tried with.",
    shape: Shape::Object(&[
        f("least", Ty::Num, true, "N/mm", "The smallest one, above 0."),
        f("most", Ty::Num, true, "N/mm", "The largest one."),
    ]),
};
