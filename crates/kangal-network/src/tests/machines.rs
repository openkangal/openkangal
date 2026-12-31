// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::map::{CompressorMap, MadeAt, Point, SpeedLine, TurbineMap};
use crate::part::{
    Cavity, CompressorPart, Heater, Holes, Passage, Restriction, TurbinePart, Turn, Warmth,
};
use std::f64::consts::PI;

/// A made-up compressor: works by the square of the speed, flows by it.
fn compressor() -> CompressorMap {
    let top = 10_000.0;
    let line = |part: f64| SpeedLine {
        speed: part * top,
        points: (0..6)
            .map(|k| {
                let q = f64::from(k) / 5.0;
                let work = 60_000.0 * part * part * (1.0 - 0.35 * q * q);
                Point {
                    flow: part * (0.12 + 0.08 * q),
                    ratio: (1.0 + work / (1005.0 * 288.15)).powf(3.5),
                    efficiency: 0.76 - 0.1 * (q - 0.5).powi(2),
                }
            })
            .collect(),
    };
    let lines = [0.25, 0.5, 0.75, 1.0].map(line).to_vec();
    CompressorMap::new(lines, MadeAt::STANDARD).unwrap()
}

/// A made-up turbine: a hole for the flow, most work at 0.7 of the speed
/// the gas would reach.
fn turbine() -> TurbineMap {
    let made = MadeAt {
        p: 2e5,
        t: 900.0,
        cp: 1120.0,
        gamma: 1.345,
    };
    let radius = 0.035;
    let line = |speed: f64| SpeedLine {
        speed,
        points: (1..=12)
            .map(|k| {
                let ratio = 1.0 + 0.15 * f64::from(k);
                let ideal = 1120.0 * 900.0 * (1.0 - ratio.powf(-0.345 / 1.345));
                let part = (speed * radius / (2.0 * ideal).sqrt() / 0.7).min(1.9);
                Point {
                    flow: 0.19 * (1.0 - (1.0 / ratio).powi(2)).sqrt() / 0.95,
                    ratio,
                    efficiency: (0.8 * part * (2.0 - part)).max(0.02),
                }
            })
            .collect(),
    };
    let lines = [1000.0, 4000.0, 7000.0, 10_000.0].map(line).to_vec();
    TurbineMap::new(lines, made).unwrap()
}

#[test]
fn a_map_gives_its_points_back() {
    let map = compressor();
    for (along, flow, work) in [(1.0, 0.12, 60_000.0), (0.0, 0.2, 39_000.0)] {
        let p = map.at(10_000.0, along);
        near(p.flow, flow, 2e-3);
        near(p.ratio, (1.0 + work / (1005.0 * 288.15f64)).powf(3.5), 2e-3);
    }
    // Between its lines it moves as similar flows do.
    let p = map.at(6000.0, 1.0);
    near(p.flow, 0.072, 2e-3);
    near(
        p.ratio,
        (1.0 + 21_600.0 / (1005.0 * 288.15f64)).powf(3.5),
        2e-3,
    );
    assert!(map.surge_margin(10_000.0, 0.0) > 0.5);
    assert!(map.surge_margin(10_000.0, 1.0).abs() < 1e-9);
    assert!(map.surge_margin(10_000.0, 1.3) < 0.0);
    // At warm and thin air it is corrected.
    let made = MadeAt::STANDARD;
    let even = Substance::Gas(Gas {
        r: made.cp * 0.4 / 1.4,
        heat: Heat::Constant(made.cp),
        ..Gas::AIR
    });
    let seen = map.corrected(&even, 0.5 * 101_325.0, 4.0 * 288.15, 10_000.0);
    near(seen.speed, 5000.0, 1e-9);
    near(seen.flows, 0.25, 1e-9);
}

#[test]
fn the_ends_of_a_map_have_no_steps() {
    let map = compressor();
    for speed in [0.0, 500.0, 6000.0, 12_000.0] {
        for along in [0.0, 1.0, 2.0] {
            let [a, b] = [along - 1e-7, along + 1e-7].map(|q| map.at(speed, q));
            assert!((a.flow - b.flow).abs() < 1e-5, "{speed} {along}");
            assert!((a.ratio - b.ratio).abs() < 1e-4, "{speed} {along}");
            assert!(a.flow >= b.flow, "{speed} {along}");
        }
    }
    let t = turbine();
    for speed in [0.0, 2000.0, 12_000.0] {
        for ratio in [1.0, 1.15, 2.8] {
            let [a, b] = [ratio - 1e-7, ratio + 1e-7].map(|r| t.at(speed, r));
            assert!((a.flow - b.flow).abs() < 2e-4, "{speed} {ratio}");
        }
    }
}

fn shaft(inertia: f64, start: f64) -> Shaft {
    Shaft {
        name: "shaft".into(),
        inertia,
        start,
        held: None,
        friction: [0.0; 2],
        passed: 1.0,
    }
}

fn on(shaft: usize) -> Turn {
    Turn::Shaft { shaft, ratio: 1.0 }
}

/// The turbocharger of an engine: exhaust gas of a piston engine drives a
/// turbine, the compressor on its shaft presses air into the engine.
fn turbocharger(gas: Curve) -> Network {
    let mut net = Network::new(Substance::Gas(Gas::AIR));
    let outside = net.open_end("outside", 101_325.0, 288.15);
    let boost = net.joint("boost");
    let engine = net.open_end("engine", 101_325.0, 288.15);
    let exhaust = net.joint("exhaust");
    let tail = net.open_end("tail pipe", 101_325.0, 288.15);
    net.sources.push(Source {
        name: "exhaust gas".into(),
        node: exhaust,
        flow: gas,
        temperature: 900.0,
        guest: None,
    });
    net.shafts.push(shaft(1.5e-5, 2000.0));
    let part = Part::Compressor(CompressorPart {
        map: compressor(),
        turn: on(0),
    });
    net.link("compressor", outside, boost, part);
    let ways = Part::Restriction(Restriction::hole(4.5e-4));
    net.link("engine's way", boost, engine, ways);
    let part = Part::Turbine(TurbinePart {
        map: turbine(),
        turn: on(0),
    });
    net.link("turbine", exhaust, tail, part);
    net
}

#[test]
fn a_turbocharger_finds_its_speed() {
    let net = turbocharger(Curve::constant(0.12));
    let m = settled(&net);
    near(-m.nodes[4].outside, 0.12, 1e-6);
    let (c, t) = (m.links[0].machine.unwrap(), m.links[2].machine.unwrap());
    let s = m.shafts[0];
    println!("{:.0} rpm, boost {:.3}, {c:?} {t:?}", s.turns(), c.ratio);
    // What the turbine gives the compressor takes; both change the gas by
    // just that.
    near(-t.power(), c.power(), 1e-6);
    let air = Substance::Gas(Gas::AIR);
    let warmed = air.enthalpy(0.0, m.nodes[1].temperature) - air.enthalpy(0.0, 288.15);
    near(m.links[0].mass * warmed, c.power(), 1e-4);
    near(m.links[2].mass, 0.12, 1e-9);
    near(m.nodes[3].temperature, 900.0, 1e-6);
    assert!(c.ratio > 1.2 && c.margin.unwrap() > 0.0);
    assert!((0.6..0.8).contains(&c.efficiency));
}

/// More exhaust gas: the shaft takes its time (turbo lag). What it gains in
/// energy is what the turbine gives more than the compressor takes.
#[test]
fn a_turbocharger_lags() {
    let more = Curve::new(vec![[0.0, 0.08], [0.05, 0.08], [0.05, 0.14]]).unwrap();
    let net = turbocharger(more);
    let r = over(&net, 2.0, 400, Start::Settled);
    let speed = |k: usize| r.moments[k].shafts[0].speed;
    println!("{} {} {}", speed(0), speed(40), speed(400));
    near(speed(9), speed(0), 1e-4);
    assert!(speed(12) < speed(0) + 0.5 * (speed(400) - speed(0)));
    let mut work = 0.0;
    for w in r.moments[11..].windows(2) {
        let power = |m: &Moment| -m.shafts[0].wanted();
        work += 0.5 * (power(&w[0]) + power(&w[1])) * (w[1].time - w[0].time);
    }
    let gained = 0.5 * 1.5e-5 * (speed(400).powi(2) - speed(11).powi(2));
    near(work, gained, 0.01);
    // It ends where the settled one stands.
    let end = settled(&turbocharger(Curve::constant(0.14)));
    near(speed(400), end.shafts[0].speed, 0.01);
}

/// A motor of constant power on a free shaft: J ω² / 2 = P t.
#[test]
fn a_motor_spins_a_shaft_up() {
    let mut net = Network::new(Substance::Gas(Gas::AIR));
    net.open_end("alone", 1e5, 300.0);
    net.shafts.push(shaft(0.01, 10.0));
    net.motors.push(Motor {
        name: "motor".into(),
        shaft: 0,
        torque: Torque::Power {
            power: 500.0,
            rated: 100.0,
        },
        course: Curve::constant(1.0),
        control: None,
    });
    let r = over(&net, 1.0, 10, Start::AsGiven);
    for m in &r.moments {
        let known = (100.0 + 2.0 * 500.0 * m.time / 0.01).sqrt();
        near(m.shafts[0].speed, known, 1e-3);
    }
}

/// A closed cycle of a gas turbine from standstill: starter, fire, idle.
/// What is asked is that the start can be followed at all, and that the
/// shaft keeps turning when the starter lets go.
#[test]
fn an_engine_starts_from_rest() {
    let mut net = Network::new(Substance::Gas(Gas::AIR));
    let outside = net.open_end("outside", 101_325.0, 288.15);
    let [pressed, hot, spent] = ["pressed", "hot", "spent"].map(|n| net.joint(n));
    let behind = net.open_end("behind", 101_325.0, 288.15);
    for (n, volume) in [(pressed, 3e-4), (hot, 3e-4), (spent, 1e-4)] {
        net.nodes[n].store = Store::Filled {
            volume,
            pressure: 101_325.0,
            temperature: 288.15,
        };
    }
    net.shafts.push(shaft(2e-5, 0.0));
    net.motors.push(Motor {
        name: "starter".into(),
        shaft: 0,
        torque: Torque::BySpeed(Curve::new(vec![[0.0, 0.08], [4000.0, 0.0]]).unwrap()),
        course: Curve::new(vec![[0.0, 1.0], [4.0, 1.0], [4.0, 0.0]]).unwrap(),
        control: None,
    });
    let map = Part::Compressor(CompressorPart {
        map: compressor(),
        turn: on(0),
    });
    net.link("compressor", outside, pressed, map);
    let fuel = vec![
        [0.0, 0.0],
        [1.0, 0.0],
        [1.5, 4e-4],
        [4.0, 9e-4],
        [8.0, 1.2e-3],
    ];
    net.link(
        "burner",
        pressed,
        hot,
        Part::Heater(Heater {
            passage: Passage {
                loss: 2.0,
                ..Passage::tube(0.06, 0.06)
            },
            warmth: Warmth::Fuel {
                flow: Curve::new(fuel).unwrap(),
                value: 43e6,
                burnt: 0.95,
                leaves: None,
            },
            control: None,
        }),
    );
    let map = Part::Turbine(TurbinePart {
        map: turbine(),
        turn: on(0),
    });
    net.link("turbine", hot, spent, map);
    let nozzle = Part::Restriction(Restriction::hole(1.2e-3));
    net.link("nozzle", spent, behind, nozzle);
    let r = over(&net, 8.0, 80, Start::AsGiven);
    for m in r.moments.iter().step_by(8) {
        println!(
            "{:.1} s {:.0} rpm {:.3} kg/s {:.0} K",
            m.time,
            m.shafts[0].turns(),
            m.links[0].mass,
            m.nodes[hot].temperature
        );
    }
    let turns = |k: usize| r.moments[k].shafts[0].turns();
    assert_eq!(turns(0), 0.0);
    assert!(turns(10) > 3000.0);
    assert!(turns(80) > 20_000.0);
    assert!(r.moments[80].links[3].jet.unwrap() > 1.0);
}

/// At a sixteenth of the pressure the Reynolds number is a sixteenth, and with
/// its fourth root twice as much is missing to the best efficiency: 0.6 is left
/// of 0.8. A map that does not say so keeps its work.
#[test]
fn a_turbine_in_thin_gas() {
    let air = Substance::Gas(Gas {
        heat: crate::gas::Heat::Constant(1120.0),
        ..Gas::AIR
    });
    let plain = turbine();
    assert_eq!(plain.work_left(&air, 1e4, 900.0), 1.0);
    let map = plain.thinner_loses(0.25);
    let left = |part: f64| map.work_left(&air, part * 2e5, 900.0);
    near(left(1.0 / 16.0) / left(1.0), 0.75, 0.01);
    near(left(1.0), 1.0, 0.01);
}

/// Holes in a disc that take their air at the rim of the room beside it, where
/// it turns with 0.43 of the disc as nothing else drives it: seen from them
/// the other 0.57 are pressure. The flow through them is that of standing
/// holes with this pressure before them.
#[test]
fn holes_fed_from_the_room_beside_a_disc() {
    let speed = 8000.0;
    let r = 0.033;
    let holes = |turns: f64| {
        Part::Holes(Holes {
            count: 4,
            diameter: 0.001,
            length: 0.002,
            rounding: 0.0,
            radii: [r; 2],
            // Far from what the room makes: it must not count.
            entering: 1.0,
            turn: Turn::At(Curve::constant(turns)),
        })
    };
    let mut net = Network::new(Substance::Gas(Gas::AIR));
    let rim = net.open_end("rim", 2e5, 350.0);
    let axis = net.joint("axis");
    let behind = net.open_end("behind", 1.9e5, 350.0);
    let room = Cavity {
        inner: 0.005,
        outer: r,
        gap: 0.001,
        entering: 0.43,
        turn: Turn::At(Curve::constant(speed)),
        side: 1.0,
        both: false,
    };
    net.link("room", axis, rim, Part::Cavity(room));
    net.link("holes", rim, behind, holes(speed));
    let m = settled(&net);
    // By hand: as warm as the node, less its own turning at the wall, plus
    // that against the holes.
    let t = m.nodes[rim].temperature;
    let gas = Gas::AIR;
    let (cp, gamma) = (gas.cp(t), gas.gamma(t));
    let wall = t - (0.43 * speed * r).powi(2) / (2.0 * cp);
    let seen = t + (speed * r).powi(2) * (0.5 - 0.43) / cp;
    let pressure = 2e5 * (seen / wall).powf(gamma / (gamma - 1.0));
    assert!(pressure > 2.2e5);

    let mut plain = Network::new(Substance::Gas(Gas::AIR));
    let from = plain.open_end("before", pressure, seen);
    let to = plain.open_end("behind", 1.9e5, 350.0);
    plain.link("holes", from, to, holes(0.0));
    let known = settled(&plain).links[0].mass;
    near(m.links[1].mass, known, 5e-3);
    // The moment on what the room did not turn yet.
    let torque = m.links[1].machine.unwrap().torque;
    near(torque, known * 0.57 * speed * r * r, 5e-3);
}

/// The room beside a disc that is closed at its axis: no flow, the pressure
/// there is lower by what the turning core makes, and the disc is pushed.
#[test]
fn the_push_on_a_disc() {
    let mut net = Network::new(Substance::Gas(Gas::AIR));
    let rim = net.open_end("rim", 2e5, 350.0);
    let axis = net.joint("axis");
    net.shafts.push(Shaft {
        held: Some(Curve::constant(8000.0)),
        ..shaft(1e-5, 8000.0)
    });
    let part = Part::Cavity(Cavity {
        inner: 0.005,
        outer: 0.033,
        gap: 0.001,
        entering: 0.43,
        turn: on(0),
        side: 1.0,
        both: false,
    });
    net.link("back of the wheel", axis, rim, part);
    net.faces.push(Face {
        name: "front".into(),
        shaft: 0,
        nodes: [rim, rim],
        inner: 0.005,
        outer: 0.033,
        side: -1.0,
    });
    let m = settled(&net);
    assert!(m.links[0].mass.abs() < 1e-9);
    // As warm as its friction makes it: see below.
    let warm = 0.5 * (m.nodes[axis].temperature + m.nodes[rim].temperature);
    let factor = (0.43f64 * 8000.0).powi(2) / (2.0 * 287.05 * warm);
    let at = |r: f64| 2e5 * (factor * (r * r - 0.033f64.powi(2))).exp();
    near(m.nodes[axis].pressure, at(0.005), 5e-3);
    // The integral of the pressure over the ring, less the even one in
    // front of it.
    let n = 2000;
    let width = 0.028 / f64::from(n);
    let back: f64 = (0..n)
        .map(|k| {
            let r = 0.005 + (f64::from(k) + 0.5) * width;
            (at(r) - 2e5) * 2.0 * PI * r * width
        })
        .sum();
    near(m.shafts[0].thrust, back, 0.02);
    // All heat goes out at the rim, half of it comes from the axis, each time
    // with what the disc throws: 6 M / ω a².
    let thrown = 6.0 * m.shafts[0].braked / (8000.0 * 0.033 * 0.033);
    let warmer = m.links[0].heat / (thrown * 1010.0);
    near(m.nodes[rim].temperature - 350.0, warmer, 0.03);
    near(m.nodes[axis].temperature - 350.0, 1.5 * warmer, 0.03);
    // Its friction warms the room and brakes the shaft.
    assert!(m.shafts[0].braked > 0.0 && m.links[0].heat > 0.0);
    near(m.shafts[0].wanted(), m.links[0].heat, 1e-9);
}
