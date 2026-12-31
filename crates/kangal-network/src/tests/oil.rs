// SPDX-License-Identifier: AGPL-3.0-or-later
//! Oil hydraulics: a cylinder behind a valve with four edges, its own frequency, pumps and
//! valves that keep a pressure or a flow. The numbers follow from the closed formulas of the
//! flow through the edges.

use super::*;
use crate::part::{Edge, Geared, Metered, Pilot, Relief, Restriction, Turn};
use std::f64::consts::PI;

fn oil() -> Network {
    Network::new(Substance::Liquid(Liquid::HYDRAULIC_OIL))
}

fn room(net: &mut Network, name: &str, pressure: f64) -> usize {
    net.node(
        name,
        Store::Filled {
            volume: 2e-5,
            pressure,
            temperature: 313.15,
        },
    )
}

fn cylinder(rooms: [usize; 2], areas: [f64; 2], start: f64, load: f64) -> Mover {
    Mover {
        name: "cylinder".into(),
        what: Moves::Rod(Rod {
            rooms: rooms.map(Some),
            areas,
            stroke: 0.2,
            start,
            mass: 500.0,
            load: Curve::constant(load),
            spring: 0.0,
            damping: 0.0,
            rub: Rub::default(),
        }),
    }
}

/// Edges of 10 mm² and 140 bar against 4 kN: 0.655 m/s with equal ends, 90 and 50 bar; with
/// a rod on one side 0.485 m/s.
#[test]
fn a_cylinder_behind_a_valve() {
    for (areas, speed, pressures) in [
        ([1e-3, 1e-3], 0.655_061, [9.0e6, 5.0e6]),
        ([1.9635e-3, 1.0014e-3], 0.484_879, [3.438_27e6, 2.747_19e6]),
    ] {
        let mut net = oil();
        let around = net.ambient;
        let supply = net.open_end("supply", 14e6 + around, 313.15);
        let tank = net.open_end("tank", around, 313.15);
        let rooms = [("A", 7e6), ("B", 7e6)].map(|(n, p)| room(&mut net, n, p));
        net.movers.push(Mover {
            name: "spool".into(),
            what: Moves::Spool(Spool {
                order: Curve::constant(1.0),
                control: None,
                quick: 600.0,
                damping: 0.9,
            }),
        });
        let edges = [
            (supply, rooms[0], 1.0),
            (rooms[1], tank, 1.0),
            (supply, rooms[1], -1.0),
            (rooms[0], tank, -1.0),
        ];
        for (from, to, side) in edges {
            let edge = Restriction {
                edge: Some(Edge {
                    spool: 0,
                    side,
                    lap: 0.0,
                }),
                ..Restriction::hole(0.611 * 1e-5)
            };
            net.link("edge", from, to, Part::Restriction(edge));
        }
        net.movers.push(cylinder(rooms, areas, 0.02, 4e3));
        let out = over(&net, 0.22, 40, Start::AsGiven);
        let m = out.moments.last().unwrap();
        near(m.movers[1].speed, speed, 0.02);
        for (n, p) in rooms.into_iter().zip(pressures) {
            near(m.nodes[n].pressure - around, p, 0.05);
        }
        assert!(!m.movers[1].at_end);
    }
}

/// 500 kg between two rooms of oil in the middle of its way: 34.38 Hz.
#[test]
fn a_shut_cylinder_rings() {
    let mut net = oil();
    let rooms = [("A", 7.1e6), ("B", 7e6)].map(|(n, p)| room(&mut net, n, p));
    net.movers.push(cylinder(rooms, [1e-3; 2], 0.1, 0.0));
    let out = within(&net, 0.15, 1500, Start::AsGiven, 1e-6);
    let speeds: Vec<[f64; 2]> = (out.moments.iter())
        .map(|m| [m.time, m.movers[0].speed])
        .collect();
    let crossings: Vec<f64> = (speeds.windows(2).skip(5))
        .filter(|w| w[0][1] * w[1][1] < 0.0)
        .map(|w| w[0][0] + (w[1][0] - w[0][0]) * w[0][1] / (w[0][1] - w[1][1]))
        .collect();
    let half = (crossings[crossings.len() - 1] - crossings[0]) / (crossings.len() - 1) as f64;
    near(0.5 / half, 34.381, 0.01);
}

/// It comes to its end and stays there.
#[test]
fn a_rod_stops_at_its_end() {
    let mut net = oil();
    let supply = net.open_end("supply", 5e6, 313.15);
    let tank = net.open_end("tank", net.ambient, 313.15);
    let rooms = [("A", 2e5), ("B", 2e5)].map(|(n, p)| room(&mut net, n, p));
    let hole = || Part::Restriction(Restriction::hole(1e-5));
    net.link("in", supply, rooms[0], hole());
    net.link("out", rooms[1], tank, hole());
    net.movers.push(cylinder(rooms, [1e-3; 2], 0.15, 0.0));
    let out = over(&net, 1.0, 50, Start::AsGiven);
    let m = out.moments.last().unwrap();
    near(m.movers[0].place, 0.2, 1e-3);
    assert!(m.movers[0].speed.abs() < 1e-3);
    let told = out.warnings(&net);
    assert!(told.iter().any(|w| matches!(w, Warning::AtEnd { .. })));
}

/// 10 cm³ a turn at 1500 1/min and 100 bar, less what leaks; its torque is V dp / 2π and
/// what rubs. As a motor it drives.
#[test]
fn a_pump_moves_its_volume() {
    let geared = |speed: f64| {
        Part::Geared(Geared {
            volume: 1e-5,
            leak: 1e-13,
            drag: 0.5,
            turn: Turn::At(Curve::constant(speed)),
        })
    };
    let mut net = oil();
    let low = net.open_end("low", 1e5, 313.15);
    let high = net.open_end("high", 101e5, 313.15);
    let pump = net.link("pump", low, high, geared(50.0 * PI));
    let motor = net.link("motor", high, low, geared(50.0 * PI));
    let m = settled(&net);
    near(m.links[pump].mass, 870.0 * (2.5e-4 - 1e-6), 1e-3);
    near(m.links[motor].mass, 876.2 * (2.5e-4 + 1e-6), 1e-3);
    let torque = |l: usize| m.links[l].machine.unwrap().torque;
    near(torque(pump), 1e-5 * 1e7 / (2.0 * PI) + 0.5, 1e-9);
    near(torque(motor), -1e-5 * 1e7 / (2.0 * PI) + 0.5, 1e-9);
}

/// A reducing valve keeps 50 bar behind it, a flow valve its flow at any pressure.
#[test]
fn valves_that_keep_something() {
    let mut net = oil();
    let supply = net.open_end("supply", 200e5, 313.15);
    let tank = net.open_end("tank", 1e5, 313.15);
    let behind = net.joint("behind");
    net.link(
        "reduces",
        supply,
        behind,
        Part::Restriction(Restriction {
            relief: Relief::By(Pilot {
                weights: [0.0, -1.0, 0.0],
                third: None,
                set: -50e5,
                band: 1e5,
            }),
            ..Restriction::hole(2e-5)
        }),
    );
    let flow = net.link(
        "keeps",
        behind,
        tank,
        Part::Metered(Metered {
            flow: 1e-4,
            opening: Curve::constant(1.0),
            control: None,
            least: 5e5,
        }),
    );
    let m = settled(&net);
    near(m.nodes[behind].pressure, 50e5, 0.02);
    near(m.links[flow].mass, 1e-4 * 873.0, 2e-3);
}
