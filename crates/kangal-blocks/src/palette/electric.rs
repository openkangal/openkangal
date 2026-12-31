// SPDX-License-Identifier: AGPL-3.0-or-later
//! The electric net of a vehicle or a house, by numbers: currents, voltages
//! and powers go one way.

use super::{boxed, Joints, Setting, Sort, Takes, Usual};
use crate::signals::{Fuse, SolarCell, StoreCapacitor, Wire};
use kangal_artisan::node::Group;
use Usual::{Number, Text};

const CURRENT: &[Takes] = &[Takes("current", None, "A")];

pub(super) const SORTS: &[Sort] = &[
    Sort {
        id: "time.wire@1",
        title: "Wire",
        summary: "How warm a wire gets by its current, with a resistance that grows with it. Above a certain current it warms without end.",
        group: Group::Heat,
        takes: CURRENT,
        gives: &[
            ("temperature", "\u{b0}C"),
            ("resistance", "Of its whole length, ohm"),
        ],
        joints: Joints::None,
        options: &[
            Setting("section", Number(1.5), "Metal, mm2"),
            Setting("across", Number(3.0), "With its cover, mm"),
            Setting("length", Number(1.0), "m"),
            Setting("resistivity", Number(1.72e-8), "At 20 \u{b0}C, ohm m"),
            Setting("grows", Number(0.003_93), "Of the resistivity, 1/K"),
            Setting("heat", Number(3.45e6), "Specific heat times density, J/(m3 K)"),
            Setting("film", Number(30.0), "To the air, W/(m2 K)"),
            Setting("room", Number(20.0), "The air, \u{b0}C; it begins with it"),
        ],
        make: |g| {
            boxed(
                Wire {
                    section: 1e-6 * g.number("section")?,
                    across: 1e-3 * g.number("across")?,
                    length: g.number("length")?,
                    resistivity: g.number("resistivity")?,
                    grows: g.number("grows")?,
                    reference: 20.0,
                    heat: g.number("heat")?,
                    film: g.number("film")?,
                    room: g.number("room")?,
                }
                .check()?,
            )
        },
    },
    Sort {
        id: "time.fuse@1",
        title: "Fuse",
        summary: "Blows after the time its maker tells for a current; parts of those times add up. Multiply the current by whole, or give that to a Switch.",
        group: Group::Control,
        takes: CURRENT,
        gives: &[
            ("whole", "1, and 0 once it has blown"),
            ("used", "The part of its time that is gone"),
        ],
        joints: Joints::None,
        options: &[
            Setting("curve", Text("15 600; 20 10; 60 0.1"), "Current, A, and time to blow, s"),
            Setting("cools", Number(60.0), "Time number with which it recovers below its curve, s"),
        ],
        make: |g| boxed(Fuse::new(g.rows("curve")?, g.number("cools")?)?),
    },
    Sort {
        id: "time.solar_cell@1",
        title: "Solar Cell",
        summary: "The current of silicon cells in a row at a voltage, by sun and temperature. The numbers are those a maker gives for 1000 W/m2 and 25 \u{b0}C.",
        group: Group::Machines,
        takes: &[
            Takes("voltage", None, "Over all cells, V"),
            Takes("sun", Some(1000.0), "W/m2"),
            Takes("temperature", Some(25.0), "Of the cells, \u{b0}C"),
        ],
        gives: &[("current", "A")],
        joints: Joints::None,
        options: &[
            Setting("light", Number(8.0), "Current by the light, A"),
            Setting("by_warmth", Number(0.004), "How it grows, A/K"),
            Setting("dark", Number(1e-9), "Current of the diode backward, A"),
            Setting("in_row", Number(0.005), "Resistance before the ends, ohm"),
            Setting("beside", Number(20.0), "Resistance beside the diode, ohm"),
            Setting("ideal", Number(1.2), "Number of the diode, 1 to 2"),
            Setting("cells", Number(1.0), "In a row"),
        ],
        make: |g| {
            boxed(
                SolarCell {
                    light: g.number("light")?,
                    by_warmth: g.number("by_warmth")?,
                    dark: g.number("dark")?,
                    in_row: g.number("in_row")?,
                    beside: g.number("beside")?,
                    ideal: g.number("ideal")?,
                    cells: g.number("cells")?,
                }
                .check()?,
            )
        },
    },
    Sort {
        id: "time.store_capacitor@1",
        title: "Store Capacitor",
        summary: "A large capacitor behind its resistance that gives the power it is asked for, or takes it.",
        group: Group::Machines,
        takes: &[Takes("power", None, "What is taken from it, W; below 0 it is charged")],
        gives: &[("voltage", "At its ends, V"), ("current", "Out of it, A")],
        joints: Joints::None,
        options: &[
            Setting("size", Number(100.0), "F"),
            Setting("resistance", Number(0.005), "Ohm"),
            Setting("start", Number(2.7), "Voltage inside at the start, V"),
        ],
        make: |g| {
            boxed(
                StoreCapacitor {
                    size: g.number("size")?,
                    resistance: g.number("resistance")?,
                    start: g.number("start")?,
                }
                .check()?,
            )
        },
    },
];
