// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is warm. Temperatures are in °C outside and in K inside.

use super::{boxed, Joints, Setting, Sort, Takes, Usual};
use crate::joints::{Damper, Meter, Path, Push, Speed, Stored};
use crate::part::Domain::Warm;
use crate::BlockError;
use kangal_artisan::node::Group;
use Usual::Number;

/// K at 0 °C.
const ZERO: f64 = 273.15;

const HEAT: &[(&str, &str)] = &[(
    "heat",
    "What goes through it from the first to the second, W",
)];

pub(super) const SORTS: &[Sort] = &[
    Sort {
        id: "time.heat_store@1",
        title: "Heat Store",
        summary: "A body with one temperature.",
        group: Group::Heat,
        takes: &[],
        gives: &[],
        joints: Joints::One(Warm),
        options: &[
            Setting("capacity", Number(500.0), "Mass times specific heat, J/K"),
            Setting("start", Number(20.0), "Its temperature at the start, \u{b0}C"),
        ],
        make: |g| {
            let start = g.number("start")? + ZERO;
            match start > 0.0 {
                true => boxed(Stored::new(Warm, g.above_0("capacity")?, start)),
                false => g.wrong("it begins below the lowest temperature there is"),
            }
        },
    },
    Sort {
        id: "time.heat_path@1",
        title: "Heat Path",
        summary: "A wall or a film: heat in proportion to the difference of the temperatures.",
        group: Group::Heat,
        takes: &[],
        gives: HEAT,
        joints: Joints::Two(Warm, Warm),
        options: &[Setting(
            "conductance",
            Number(1.0),
            "W/K: of a wall conductivity times area over thickness, of a film its coefficient times area",
        )],
        make: |g| {
            boxed(Damper {
                of: [Warm; 2],
                size: g.not_below_0("conductance")?,
            })
        },
    },
    Sort {
        id: "time.radiation@1",
        title: "Radiation",
        summary: "Heat between two temperatures without touch.",
        group: Group::Heat,
        takes: &[],
        gives: HEAT,
        joints: Joints::Two(Warm, Warm),
        options: &[
            Setting("area", Number(0.01), "m2"),
            Setting("emissivity", Number(0.9), "Of both together, 0 to 1"),
        ],
        make: |g| {
            let e = g.number("emissivity")?;
            match (0.0..=1.0).contains(&e) {
                true => boxed(Path {
                    area: g.not_below_0("area")? * e,
                }),
                false => BlockError::drawn("an emissivity lies between 0 and 1"),
            }
        },
    },
    Sort {
        id: "time.heat_source@1",
        title: "Heat Source",
        summary: "Puts heat into a place.",
        group: Group::Heat,
        takes: &[Takes("power", None, "W; below 0 it takes heat out")],
        gives: &[],
        joints: Joints::One(Warm),
        options: &[],
        make: |_| boxed(Push([Warm])),
    },
    Sort {
        id: "time.temperature@1",
        title: "Given Temperature",
        summary: "Keeps a place at a temperature, whatever that takes: the air around.",
        group: Group::Heat,
        takes: &[Takes("temperature", Some(20.0), "\u{b0}C")],
        gives: &[],
        joints: Joints::One(Warm),
        options: &[],
        make: |_| {
            boxed(Speed {
                of: [Warm],
                plus: ZERO,
            })
        },
    },
    Sort {
        id: "time.thermometer@1",
        title: "Thermometer",
        summary: "Tells the temperature of a place.",
        group: Group::Heat,
        takes: &[],
        gives: &[("temperature", "\u{b0}C")],
        joints: Joints::One(Warm),
        options: &[],
        make: |_| {
            boxed(Meter {
                of: [Warm],
                plus: -ZERO,
                start: 0.0,
            })
        },
    },
];
