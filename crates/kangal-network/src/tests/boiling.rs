// SPDX-License-Identifier: AGPL-3.0-or-later
//! Water that boils and a refrigerant. The answers were found outside this program, by a
//! march along the pipe and from the states of the cycle.

use super::*;
use crate::part::{Displacer, Expander, Heater, Passage, Restriction, Turn, Warmth};
use kangal_matdata::real::RealFluid;

fn water() -> Network {
    Network::new(Substance::Real(Real::new(RealFluid::Water)))
}

fn cold() -> Network {
    Network::new(Substance::Real(Real::new(RealFluid::R134a)))
}

/// An open end where the fluid boils, a part of it vapour.
fn boiling_end(net: &mut Network, name: &str, p: f64, vapour: f64) -> usize {
    let n = net.open_end(name, p, 300.0);
    net.nodes[n].vapour = Some(vapour);
    n
}

fn turns(speed: f64) -> Turn {
    Turn::At(Curve::constant(speed))
}

/// 0.05 kg/s of water of 150 °C and 1 MPa in a level smooth pipe of 15 mm and 4 m that
/// takes up 60 kW: it leaves at 982 781 Pa with 0.532 06 of it vapour.
#[test]
fn water_boils_in_a_pipe() {
    let mut net = water();
    let begin = net.joint("in");
    net.sources.push(Source {
        name: "feed".into(),
        node: begin,
        flow: Curve::constant(0.05),
        temperature: 423.15,
        guest: None,
    });
    const PIECES: usize = 40;
    let mut at = begin;
    for k in 1..=PIECES {
        let next = match k {
            PIECES => net.open_end("out", 982_781.0, 300.0),
            _ => net.joint(&format!("{k}")),
        };
        let piece = Heater {
            passage: Passage::tube(4.0 / PIECES as f64, 0.015),
            warmth: Warmth::Power(Curve::constant(60e3 / PIECES as f64)),
            control: None,
        };
        net.link(&format!("piece {k}"), at, next, Part::Heater(piece));
        at = next;
    }
    let m = settled(&net);
    near(m.nodes[begin].pressure - 982_781.0, 17_219.0, 0.01);
    near(m.nodes[at].vapour.unwrap(), 0.532_06, 1e-3);
    near(m.nodes[at].temperature, 452.282, 1e-4);
}

/// Between 280 and 320 K: 35.07 kJ for each kilogram pressed with 0.7, and 0.2975 of it
/// vapour behind the valve.
#[test]
fn the_parts_of_a_cooling_plant() {
    let mut net = cold();
    let low = boiling_end(&mut net, "low", 372_708.0, 1.0);
    let high = net.open_end("high", 1_216_620.0, 330.0);
    let press = net.link(
        "compressor",
        low,
        high,
        Part::Displacer(Displacer {
            volume: 1e-4,
            filled: Curve::constant(0.9),
            efficiency: Curve::constant(0.7),
            turn: turns(100.0 * std::f64::consts::PI),
        }),
    );
    let m = settled(&net);
    let own = &m.links[press];
    near(own.mass, 18.228 * 1e-4 * 0.9 * 50.0, 1e-3);
    let power = own.machine.unwrap().power();
    near(power / own.mass, 35_069.0, 2e-3);
    near(own.machine.unwrap().efficiency, 0.7, 1e-6);

    let mut net = cold();
    let from = boiling_end(&mut net, "from", 1_216_620.0, 0.0);
    let to = net.open_end("to", 372_708.0, 300.0);
    net.link(
        "valve",
        from,
        to,
        Part::Restriction(Restriction::hole(1e-6)),
    );
    let m = settled(&net);
    near(m.nodes[to].vapour.unwrap(), 0.297_49, 1e-3);
    near(m.nodes[to].temperature, 280.0, 1e-4);
}

/// Steam of 1 MPa and 300 °C to 10 kPa through a wheel that uses 0.8: ideal work 3051.70 -
/// 2257.22 kJ/kg.
#[test]
fn a_steam_turbine() {
    let mut net = water();
    let from = net.open_end("boiler", 1e6, 573.15);
    let to = net.open_end("condenser", 1e4, 300.0);
    let wheel = net.link(
        "turbine",
        from,
        to,
        Part::Expander(Expander {
            area: 1e-4,
            efficiency: 0.8,
            speed: 300.0,
            turn: turns(300.0),
        }),
    );
    let m = settled(&net);
    let own = &m.links[wheel];
    near(own.mass, 0.131_428, 1e-4);
    near(
        -own.machine.unwrap().power() / own.mass,
        0.8 * 794_486.0,
        1e-3,
    );
    near(m.nodes[to].enthalpy, 3_051_703.0 - 0.8 * 794_486.0, 1e-3);
}

/// A room half full: steam leaves above and water below.
#[test]
fn a_drum_gives_each_phase_apart() {
    let mut net = water();
    let drum = net.node(
        "drum",
        Store::Filled {
            volume: 0.1,
            pressure: 1e6,
            temperature: 300.0,
        },
    );
    net.nodes[drum].vapour = Some(0.01);
    let ends = [("steam", Draw::Vapour), ("water", Draw::Liquid)].map(|(name, what)| {
        let out = net.open_end(name, 0.99e6, 300.0);
        let link = net.link(name, drum, out, Part::Restriction(Restriction::hole(1e-6)));
        net.draws(link, 0, what);
        out
    });
    let out = over(&net, 1.0, 10, Start::AsGiven);
    let m = out.moments.last().unwrap();
    // Throttled steam dries, water gives off a trace.
    near(m.nodes[ends[0]].enthalpy, 2_777_119.5, 1e-3);
    near(m.nodes[ends[1]].enthalpy, 762_682.8, 2e-3);
    assert!(m.nodes[drum].pressure < 1e6);
}

/// A closed plant with air on both sides: what the condenser gives off is what the
/// evaporator takes up and the compressor adds, and the circuit holds its charge.
#[test]
fn a_closed_circuit_keeps_its_charge() {
    let mut net = cold();
    net.fluids.push(Substance::Gas(Gas::AIR));
    let tank = net.node(
        "receiver",
        Store::Filled {
            volume: 1e-3,
            pressure: 1.2e6,
            temperature: 300.0,
        },
    );
    net.nodes[tank].vapour = Some(0.05);
    net.charges.push(Charge {
        node: tank,
        mass: 0.6,
    });
    let [behind_valve, suction, hot] = ["behind the valve", "suction", "hot"].map(|n| net.joint(n));
    let valve = Restriction {
        quick: true,
        ..Restriction::hole(0.7e-6)
    };
    let l = net.link("valve", tank, behind_valve, Part::Restriction(valve));
    net.draws(l, 0, Draw::Liquid);
    let pipe = || Part::Passage(Passage::fitting(0.01, 1.0));
    let evaporator = net.link("evaporator", behind_valve, suction, pipe());
    let press = net.link(
        "compressor",
        suction,
        hot,
        Part::Displacer(Displacer {
            volume: 2e-5,
            filled: Curve::constant(0.9),
            efficiency: Curve::constant(0.7),
            turn: turns(300.0),
        }),
    );
    let condenser = net.link("condenser", hot, tank, pipe());
    let mut air = |name: &str, t: f64| {
        let ends = [1.001e5, 1e5].map(|p| net.open_end(name, p, t));
        for n in ends {
            net.nodes[n].fluid = 1;
        }
        net.link(
            name,
            ends[0],
            ends[1],
            Part::Restriction(Restriction::hole(0.05)),
        )
    };
    let (room, outside) = (air("room", 295.0), air("outside", 300.0));
    for (name, links, conductance) in [
        ("evaporator", [room, evaporator], 300.0),
        ("condenser", [condenser, outside], 400.0),
    ] {
        net.exchangers.push(Exchanger {
            name: name.into(),
            links,
            conductance,
            films: None,
            arrangement: Arrangement::Counter,
            body: None,
        });
    }
    let m = settled(&net);
    let power = m.links[press].machine.unwrap().power();
    assert!(power > 0.0 && m.exchangers[0] > power, "{m:?}");
    near(m.exchangers[1], m.exchangers[0] + power, 1e-3);
    assert!(m.nodes[behind_valve].temperature < 295.0);
    assert!(m.nodes[hot].pressure > 2.0 * m.nodes[suction].pressure);
}

/// Hotter than the formulas reach is refused, not told.
#[test]
fn out_of_reach_is_refused() {
    let mut net = water();
    let from = net.open_end("from", 2e5, 1100.0);
    let to = net.open_end("to", 1e5, 1100.0);
    net.link("hole", from, to, Part::Restriction(Restriction::hole(1e-5)));
    let e = run(&net, &Run::default(), &mut |_| true).unwrap_err();
    assert!(matches!(e, NetworkError::OutOfRange { .. }), "{e}");
}
