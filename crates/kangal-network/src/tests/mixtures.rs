// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gases that mix: humid air, and what a flame leaves.

use super::*;
use crate::part::{Burning, Heater, Passage, Restriction, Warmth};
use kangal_burn::{flame_complete, Feed};

/// Air through a burner of methane and out through a nozzle: `fuel` kg/s.
fn burner(fuel: f64) -> (Network, usize) {
    let mut net = Network::new(Substance::Gas(Gas::AIR));
    let gas = Fuel::Methane;
    net.guests.push(Guest {
        name: "burnt gas".into(),
        fluid: 0,
        gas: Gas::burnt(gas).unwrap(),
    });
    let a = net.open_end("in", 1.5e5, 600.0);
    let b = net.joint("hot");
    let c = net.open_end("out", 1e5, 600.0);
    let part = Heater {
        passage: Passage::fitting(0.05, 1.0),
        warmth: Warmth::Fuel {
            flow: Curve::constant(fuel),
            value: gas.lower_heat(),
            burnt: 1.0,
            leaves: Some(Burning {
                guest: 0,
                air: gas.air(),
            }),
        },
        control: None,
    };
    net.link("burner", a, b, Part::Heater(part));
    net.link("nozzle", b, c, Part::Restriction(Restriction::hole(5e-4)));
    (net, b)
}

/// A lean flame is as hot as the one `kangal-burn` works out from the same
/// feed when nothing falls apart, and leaves the gas its fuel makes.
#[test]
fn a_lean_flame() {
    let fuel = 1.8e-3;
    let (net, hot) = burner(fuel);
    let m = settled(&net);
    balanced(&m);
    let air = m.links[0].mass;
    let mut feed = Feed::new(Fuel::Methane, air / fuel / Fuel::Methane.air());
    feed.air_temperature = 600.0;
    assert!(feed.air_ratio > 1.5, "{}", feed.air_ratio);
    let known = flame_complete(&feed, 1.5e5).unwrap();
    near(m.nodes[hot].temperature, known.temperature, 1e-3);
    let left = fuel * (1.0 + Fuel::Methane.air()) / (air + fuel);
    near(m.shares[hot][0], left, 1e-5);
    assert_eq!(m.links[0].fed, Some(1.0));
    assert!(net_is_quiet(&m, &net));
}

fn net_is_quiet(m: &Moment, net: &Network) -> bool {
    let out = Outcome {
        moments: vec![m.clone()],
        ..Outcome::default()
    };
    out.warnings(net).is_empty()
}

/// With more fuel than the air can burn no more heat comes out than that air
/// gives, and it is said.
#[test]
fn a_flame_short_of_air() {
    let (net, hot) = burner(0.03);
    let m = settled(&net);
    let air = m.links[0].mass;
    let fed = air / Fuel::Methane.air() / 0.03;
    assert!(fed < 0.9);
    near(m.links[0].fed.unwrap(), fed, 1e-5);
    near(m.shares[hot][0], 1.0, 1e-5);
    assert!(!net_is_quiet(&m, &net));
}

/// Two streams of air, one dry and one with vapour: the shares go by the
/// flows, and so does the heat.
#[test]
fn humid_air_meets_dry_air() {
    let mut net = Network::new(Substance::Gas(Gas::AIR));
    let steam = Gas::steam();
    net.guests.push(Guest {
        name: "vapour".into(),
        fluid: 0,
        gas: steam,
    });
    let dry = net.open_end("dry", 1.02e5, 290.0);
    let wet = net.open_end("wet", 1.02e5, 330.0);
    let met = net.joint("met");
    let out = net.open_end("out", 1e5, 290.0);
    net.shares.push(Share {
        node: wet,
        guest: 0,
        part: 0.1,
    });
    let hole = |area| Part::Restriction(Restriction::hole(area));
    net.link("dry", dry, met, hole(1e-3));
    net.link("wet", wet, met, hole(2e-3));
    net.link("out", met, out, hole(3e-3));
    // Steam blown in.
    net.sources.push(Source {
        name: "steam".into(),
        node: met,
        flow: Curve::constant(0.01),
        temperature: 400.0,
        guest: Some(0),
    });
    let m = settled(&net);
    let [a, b] = [m.links[0].mass, m.links[1].mass];
    let share = (0.1 * b + 0.01) / (a + b + 0.01);
    near(m.shares[met][0], share, 1e-6);
    near(m.links[2].mass, a + b + 0.01, 1e-6);
    let t = m.nodes[met].temperature;
    let air = Gas::AIR;
    let brought = a * air.enthalpy(290.0)
        + b * (0.9 * air.enthalpy(330.0) + 0.1 * steam.enthalpy(330.0))
        + 0.01 * steam.enthalpy(400.0);
    let holds = (a + b + 0.01) * ((1.0 - share) * air.enthalpy(t) + share * steam.enthalpy(t));
    assert!((brought - holds).abs() < 1.0, "{brought} {holds}");
}

/// A room washed out by another gas as heavy and as warm: what is left of
/// the first fades as exp(-ṁ t / M).
#[test]
fn a_room_is_washed_out() {
    let even = Gas {
        heat: Heat::Constant(1005.0),
        ..Gas::AIR
    };
    let mut net = Network::new(Substance::Gas(even));
    net.guests.push(Guest {
        name: "marked".into(),
        fluid: 0,
        gas: even,
    });
    let room = net.node(
        "room",
        Store::Filled {
            volume: 0.01,
            pressure: 1.2e5,
            temperature: 300.0,
        },
    );
    let out = net.open_end("out", 1.0e5, 300.0);
    net.link(
        "hole",
        room,
        out,
        Part::Restriction(Restriction::hole(1e-5)),
    );
    // As much as leaves at the start.
    let flow = {
        let mut still = net.clone();
        still.nodes[room].store = Store::Held {
            pressure: Curve::constant(1.2e5),
            temperature: Curve::constant(300.0),
        };
        settled(&still).links[0].mass
    };
    net.sources.push(Source {
        name: "washes".into(),
        node: room,
        flow: Curve::constant(flow),
        temperature: 300.0,
        guest: Some(0),
    });
    let mass = 1.2e5 * 0.01 / (287.05 * 300.0);
    let time = mass / flow;
    let r = over(&net, time, 10, Start::AsGiven);
    let last = r.moments.last().unwrap();
    near(last.nodes[room].pressure, 1.2e5, 1e-3);
    near(1.0 - last.shares[room][0], (-1.0f64).exp(), 3e-3);
}
