// SPDX-License-Identifier: AGPL-3.0-or-later
//! The types of the air of a room in the file (docs/design/air-of-rooms.md).

use crate::format::{f, opt, req, unit, Shape, Ty, TypeDef};

const VEC3: Ty = Ty::Arr(&Ty::Num);

pub(super) const GASES: TypeDef = TypeDef {
    name: "FlowGases",
    doc: "Gases that mix into the air of a flow. A load form `gases_in` on the faces where air enters says how much of each it brings.",
    shape: Shape::Object(&[
        req("kinds", Ty::Arr(&Ty::Obj("CarriedGas")), "Three; the first is not `None`, those that are stand last, and no other stands twice."),
        req("weighs", Ty::Bool, "The mixture is as heavy as it is: light gases rise."),
    ]),
};

pub(super) const GAS: TypeDef = TypeDef {
    name: "CarriedGas",
    doc: "A gas beside the air.",
    shape: Shape::Choice(&[
        unit("None", "Nothing."),
        unit(
            "Water",
            "Water vapour. With heat it settles on walls colder than its dew point.",
        ),
        unit("CarbonDioxide", "Carbon dioxide."),
        unit("CarbonMonoxide", "Carbon monoxide."),
        unit("Methane", "Methane."),
        unit("Propane", "Propane."),
        unit("Hydrogen", "Hydrogen."),
        unit("Helium", "Helium."),
        unit("Ammonia", "Ammonia."),
        unit("Oxygen", "Oxygen beyond that of the air."),
        unit("Argon", "Argon beyond that of the air."),
    ]),
};

pub(super) const PEOPLE: TypeDef = TypeDef {
    name: "FlowPeople",
    doc: "The people in a room, for how warm they feel.",
    shape: Shape::Object(&[
        f(
            "met",
            Ty::Num,
            true,
            "met",
            "What a body makes of heat, 0.8 to 4; 1 met is 58.15 W/m\u{b2}.",
        ),
        f(
            "work",
            Ty::Num,
            false,
            "met",
            "What of it goes into outward work. Default: 0.",
        ),
        f(
            "clo",
            Ty::Num,
            true,
            "clo",
            "The clothes, 0 to 2; 1 clo is 0.155 m\u{b2}\u{b7}K/W.",
        ),
        req(
            "humidity",
            Ty::Num,
            "The relative humidity, 0 to 1, where no water vapour mixes into the air.",
        ),
        opt(
            "draught",
            Ty::Obj("FlowDraught"),
            "Which numbers tell of the draught. Default: `Usual`.",
        ),
    ]),
};

pub(super) const DRAUGHT: TypeDef = TypeDef {
    name: "FlowDraught",
    doc: "The numbers of the formula for how many a draught troubles.",
    shape: Shape::Choice(&[
        unit("Usual", "3.413, 0.369 and the power 0.622."),
        unit("Older", "3.14, 0.37 and the power 0.62."),
    ]),
};

pub(super) const VALUES: TypeDef = TypeDef {
    name: "AirValues",
    doc: "What came of the air of a room.",
    shape: Shape::Object(&[
        opt("age", Ty::Obj("AirAge"), "How long ago the air came in."),
        f("dew", Ty::Num, false, "kg/s", "Water that settles on the walls."),
        opt("wettest", Ty::Num, "The highest relative humidity; above 1 mist would form."),
        opt("felt", Ty::Arr(&Ty::Obj("AirFelt")), "How people feel, by height above the floor."),
        opt("poor", Ty::Num, "The part of the air up to 1.8 m above the floor in which more than a tenth of the people is not content."),
    ]),
};

pub(super) const AGE: TypeDef = TypeDef {
    name: "AirAge",
    doc: "How long ago the air of a room came in.",
    shape: Shape::Object(&[
        f("mean", Ty::Num, true, "s", "Of the whole room."),
        f("leaves", Ty::Num, true, "s", "Of the air that leaves."),
        f("oldest", Ty::Num, true, "s", "Of the oldest."),
        f("oldest_at", VEC3, true, "mm", "Where that is."),
        f(
            "changes_in",
            Ty::Num,
            true,
            "s",
            "All air is changed in this time: twice the mean age.",
        ),
        req(
            "worth",
            Ty::Num,
            "The least time that needs over that: 1 of a plug, 0.5 of stirred air.",
        ),
    ]),
};

pub(super) const FELT: TypeDef = TypeDef {
    name: "AirFelt",
    doc: "How people feel at one height above the floor, from the means of the air there.",
    shape: Shape::Object(&[
        f("height", Ty::Num, true, "m", "Above the floor."),
        f(
            "air",
            Ty::Num,
            true,
            "\u{b0}C",
            "The temperature of the air.",
        ),
        f("speed", Ty::Num, true, "m/s", "Its speed."),
        req("humidity", Ty::Num, "Its relative humidity."),
        req("vote", Ty::Num, "The mean vote: -3 cold, 0 neither, 3 hot."),
        f(
            "dissatisfied",
            Ty::Num,
            true,
            "%",
            "So many people are not content.",
        ),
        f(
            "draught",
            Ty::Num,
            false,
            "%",
            "So many are troubled by the draught. Absent outside 20 to 26 \u{b0}C and 0.5 m/s.",
        ),
    ]),
};
