// SPDX-License-Identifier: AGPL-3.0-or-later
//! The types of walls that shine in a flow, and of the sun (docs/design/flow-shine.md).

use crate::format::{f, fields, opt, req, value, Shape, Ty, TypeDef};

pub(super) const SHINE: TypeDef = TypeDef {
    name: "FlowShine",
    doc: "Warm walls of a flow shine at each other, alike at all wave lengths and evenly to all sides.",
    shape: Shape::Object(&[
        req("walls", Ty::Num, "The part of a black body's light that walls send out and take up, 0 to 1, where no load `shining_wall` says otherwise."),
        f("swallows", Ty::Num, false, "1/m", "The part of the light the fluid swallows on each metre, 0 or more. Default: 0, it is clear."),
        f("around", Ty::Num, false, "\u{b0}C", "How warm is what walls see through openings or far away. Absent: as what would come in from there."),
        opt("sun", Ty::Obj("FlowSun"), "The sun shines on the walls. Does nothing where `swallows` is above 0. Absent: it does not."),
    ]),
};

pub(super) const SUN: TypeDef = TypeDef {
    name: "FlowSun",
    doc: "The sun on the walls of a flow. It stands still.",
    shape: Shape::Object(&[
        req("by", Ty::Obj("SunBy"), "Where it stands and how strong it is."),
        req("takes", Ty::Num, "The part of its light that walls take up, 0 to 1, where no load `shining_wall` says otherwise."),
        opt("through", Ty::Num, "The part of it that comes through glass before the bodies, 0 to 1. Default: 1."),
    ]),
};

pub(super) const BY: TypeDef = TypeDef {
    name: "SunBy",
    doc: "Where the sun stands and how strong it is.",
    shape: Shape::Choice(&[
        fields(
            "Given",
            &[
                req(
                    "towards",
                    Ty::Vec3,
                    "The way to it along the axes of the bodies: not all 0, of any length.",
                ),
                f(
                    "strength",
                    Ty::Num,
                    true,
                    "W/m\u{b2}",
                    "Square to that way; 0 or more. Sky and ground add nothing.",
                ),
            ],
            "As it is typed.",
        ),
        value(
            "Place",
            Ty::Obj("SunHere"),
            "Under a clear sky at a place and a time, with the light of the sky and of the ground.",
        ),
    ]),
};

pub(super) const HERE: TypeDef = TypeDef {
    name: "SunHere",
    doc: "A place on earth and a time.",
    shape: Shape::Object(&[
        f("latitude", Ty::Num, true, "\u{b0}", "-90 to 90, north positive."),
        f("longitude", Ty::Num, true, "\u{b0}", "-180 to 180, east positive."),
        req("day", Ty::Arr(&Ty::Int), "Year (1950 to 2050), month and day by the clock there."),
        f("hour", Ty::Num, true, "h", "By the clock there, 0 to 24."),
        f("zone", Ty::Num, true, "h", "By how much that clock is ahead of Greenwich, -12 to 14."),
        f("height", Ty::Num, false, "m", "Above the sea, 0 to 5000. Default: 0."),
        req("north", Ty::Obj("Toward"), "The axis of the bodies that points north. Where it stands upright by `down`, the next axis does."),
        opt("clouds", Ty::Num, "The part of all its light that clouds keep away, 0 to 1. Default: 0."),
    ]),
};
