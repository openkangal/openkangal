// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::map::PumpCurve;
use crate::part::{Heater, Labyrinth, Leak, Passage, PumpPart, Restriction, Turn, Warmth};

fn air() -> Network {
    Network::new(Substance::Gas(Gas::AIR))
}

/// A gas whose heat capacity does not change, for closed formulas.
fn even_air() -> Network {
    Network::new(Substance::Gas(Gas {
        heat: Heat::Constant(1004.675),
        ..Gas::AIR
    }))
}

/// A bottle empties through a hole into the open while the hole is choked,
/// without heat from its wall: p = p₀ (1 + (γ-1)/2 · k t)^(-2γ/(γ-1)),
/// k the rate at which its mass leaves at the start.
#[test]
fn a_bottle_empties() {
    let mut net = even_air();
    let volume = 0.01;
    let bottle = net.node(
        "bottle",
        Store::Filled {
            volume,
            pressure: 1e6,
            temperature: WARM,
        },
    );
    let out = net.open_end("out", 1e5, WARM);
    net.link(
        "hole",
        bottle,
        out,
        Part::Restriction(Restriction::hole(1e-5)),
    );
    let r = over(&net, 6.0, 30, Start::AsGiven);
    let gamma: f64 = 1.4;
    let (rt, area) = (287.05 * WARM, 1e-5);
    let choked = (gamma / rt).sqrt() * (2.0 / (gamma + 1.0)).powf(3.0);
    let rate = area * choked * rt / volume;
    for m in &r.moments {
        let base: f64 = 1.0 + 0.2 * rate * m.time;
        near(m.nodes[bottle].pressure, 1e6 * base.powf(-7.0), 0.003);
        near(m.nodes[bottle].temperature, WARM * base.powi(-2), 0.003);
    }
}

/// Ventilation: a fan draws air through a filter and blows it into two
/// ducts. The flow is where the curve of the fan meets the resistance; the
/// ducts share it by the root of their losses.
#[test]
fn a_ventilation_with_two_branches() {
    let mut net = air();
    let outside = net.open_end("outside", 101_325.0, WARM);
    let [before, behind] = ["before the fan", "behind the fan"].map(|n| net.joint(n));
    let room = net.open_end("room", 101_325.0, WARM);
    let filter = Passage::fitting(0.3, 6.0);
    let ducts = [4.0, 9.0].map(|loss| Passage::fitting(0.2, loss));
    let (fa, da) = (filter.area, ducts[0].area);
    net.link("filter", outside, before, Part::Passage(filter));
    let rho = 101_325.0 / (287.05 * WARM);
    // 0.3 m³/s against 240 Pa.
    let curve = PumpCurve::rated(0.3, 240.0 / rho, 0.6, 150.0).unwrap();
    net.link(
        "fan",
        before,
        behind,
        Part::Pump(PumpPart {
            curve,
            turn: Turn::At(Curve::constant(150.0)),
        }),
    );
    for (i, d) in ducts.into_iter().enumerate() {
        net.link(&format!("duct {i}"), behind, room, Part::Passage(d));
    }
    let m = settled(&net);
    balanced(&m);
    let q = m.links[1].mass / rho;
    // Both ducts: Q = √(2 Δp / ρ) A (1/√4 + 1/√9).
    let both = 0.5 * rho / (da * (1.0 / 2.0 + 1.0 / 3.0)).powi(2);
    let all = 0.5 * rho * 6.0 / (fa * fa) + both;
    let known = (320.0 / (all + 80.0 / 0.09)).sqrt();
    println!("{q} m³/s, by hand {known}");
    near(q, known, 0.01);
    near(m.links[2].mass / m.links[3].mass, 1.5, 0.01);
    let fan = m.links[1].machine.unwrap();
    assert!((0.5..0.62).contains(&fan.efficiency));
}

/// The same fan at half its speed moves half the air, at a quarter of the
/// pressure and an eighth of the power.
#[test]
fn a_fan_follows_its_speed() {
    let at = |speed: f64| {
        let mut net = air();
        let a = net.open_end("a", 101_325.0, WARM);
        let b = net.joint("b");
        let c = net.open_end("c", 101_325.0, WARM);
        let curve = PumpCurve::rated(0.3, 200.0, 0.6, 150.0).unwrap();
        let turn = Turn::At(Curve::constant(speed));
        net.link("fan", a, b, Part::Pump(PumpPart { curve, turn }));
        net.link("duct", b, c, Part::Passage(Passage::fitting(0.25, 8.0)));
        let m = settled(&net);
        (m.links[0].mass, m.links[0].machine.unwrap().power())
    };
    let (full, half) = (at(150.0), at(75.0));
    near(half.0 / full.0, 0.5, 0.01);
    near(half.1 / full.1, 0.125, 0.01);
}

/// A burner: the heat of the fuel is in the gas, its mass too.
#[test]
fn a_burner_adds_heat_and_mass() {
    let mut net = air();
    let a = net.open_end("in", 1.2e5, WARM);
    let b = net.joint("hot");
    let c = net.open_end("out", 1e5, WARM);
    let fuel = 5e-4;
    net.link(
        "burner",
        a,
        b,
        Part::Heater(Heater {
            passage: Passage::fitting(0.05, 2.0),
            warmth: Warmth::Fuel {
                flow: Curve::constant(fuel),
                value: 43e6,
                burnt: 0.98,
                leaves: None,
            },
            control: None,
        }),
    );
    net.link("nozzle", b, c, Part::Restriction(Restriction::hole(5e-4)));
    let m = settled(&net);
    balanced(&m);
    let air_in = m.links[0].mass;
    near(m.links[1].mass, air_in + fuel, 1e-6);
    let gas = Substance::Gas(Gas::AIR);
    let gained = (air_in + fuel) * gas.enthalpy(1e5, m.nodes[b].temperature)
        - air_in * gas.enthalpy(1e5, WARM);
    near(gained, 43e6 * 0.98 * fuel, 1e-4);
    // At rest behind it, the push of the jet is its momentum.
    let push = m.links[1].jet.unwrap();
    assert!(push > 0.0 && !m.links[1].choked);
}

/// Two labyrinths one behind the other share the pressure so that both pass
/// the same air; the room between them settles there (Martin's formula by
/// hand: the squares of the pressures). Neither is near the flow at which it
/// chokes, 0.426 of p / √(R T) behind four teeth.
#[test]
fn a_room_between_two_seals() {
    let mut net = even_air();
    let high = net.open_end("high", 3e5, 400.0);
    let room = net.joint("room");
    let low = net.open_end("low", 1.5e5, 400.0);
    let seal = |teeth| Labyrinth {
        teeth,
        clearance: 2e-4,
        diameter: 0.06,
        pitch: 0.003,
        discharge: 0.7,
        stepped: true,
        law: Leak::Stodola,
        follows: None,
    };
    net.link("inner", high, room, Part::Labyrinth(seal(6)));
    net.link("outer", room, low, Part::Labyrinth(seal(4)));
    let m = settled(&net);
    balanced(&m);
    // (9 - p²) / 6 = (p² - 2.25) / 4: p² = 4.95.
    near(m.nodes[room].pressure, 1e5 * 4.95f64.sqrt(), 1e-3);
    near(m.nodes[room].temperature, 400.0, 1e-6);
}

/// Steady at every moment while the pressure before a nozzle rises slowly:
/// the flow stops growing with the ratio and grows with the pressure.
#[test]
fn a_slow_sweep() {
    let mut net = even_air();
    let rising = Curve::new(vec![[0.0, 1.1e5], [10.0, 5e5]]).unwrap();
    let a = net.node(
        "in",
        Store::Held {
            pressure: rising,
            temperature: Curve::constant(300.0),
        },
    );
    let b = net.open_end("out", 1e5, 300.0);
    net.link("nozzle", a, b, Part::Restriction(Restriction::hole(1e-4)));
    let asked = Run {
        how: How::Slowly,
        time: 10.0,
        kept: 20,
        error: 1e-3,
    };
    let r = run(&net, &asked, &mut |_| true).unwrap();
    assert_eq!(r.moments.len(), 21);
    assert!(r.without.is_empty());
    let last = &r.moments[20];
    assert!(last.links[0].choked && !r.moments[0].links[0].choked);
    near(
        last.links[0].mass,
        1e-4 * 0.04042 * 5e5 / 300f64.sqrt(),
        1e-3,
    );
    // Momentum and pressure of a choked jet: F = p₀ A (1.268 - 0.2) for
    // no losses; the jet here keeps 0.97 of its speed.
    let push = last.links[0].jet.unwrap();
    near(push, 5e5 * 1e-4 * (1.268 - 0.2), 0.03);
}
