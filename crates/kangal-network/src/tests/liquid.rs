// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::map::PumpCurve;
use crate::part::{Heater, Passage, PumpPart, Restriction, Turn, Wall, Warmth};
use std::f64::consts::PI;

fn water() -> Network {
    Network::new(Substance::Liquid(Liquid::WATER))
}

fn hold(speed: f64) -> Turn {
    Turn::At(Curve::constant(speed))
}

/// Three open tanks joined at one point: F. M. White, *Fluid Mechanics*,
/// chapter 6, gives the way of solving it (three levels, pipes of 8, 6 and
/// 4 cm); the numbers are those of Colebrook's formula solved by bisection
/// outside this program.
#[test]
fn three_tanks_share_their_water() {
    let mut net = water();
    let p = net.ambient;
    let ends = [20.0, 100.0, 40.0].map(|z| {
        let name = format!("tank at {z} m");
        net.open_end(&name, p + 998.0 * 9.80665 * z, WARM)
    });
    let joint = net.joint("joint");
    let pipes = [
        (100.0, 0.08, 0.24e-3),
        (150.0, 0.06, 0.12e-3),
        (160.0, 0.04, 0.20e-3),
    ];
    for (i, (length, d, rough)) in pipes.into_iter().enumerate() {
        let pipe = Passage {
            roughness: rough,
            ..Passage::tube(length, d)
        };
        net.link(&format!("pipe {i}"), ends[i], joint, Part::Passage(pipe));
    }
    let m = settled(&net);
    balanced(&m);
    let flows: Vec<f64> = m.links.iter().map(|l| l.mass / 998.0).collect();
    println!("{flows:?}");
    for (found, known) in flows.iter().zip(THREE_TANKS) {
        assert!((found - known).abs() < 0.03 * 0.0143);
    }
}

const THREE_TANKS: [f64; 3] = [-0.014_332, 0.013_127, 0.001_205];

/// An open tank empties through a hole: the root of the level falls evenly
/// (Torricelli).
#[test]
fn a_tank_empties() {
    let mut net = water();
    let tank = net.node(
        "tank",
        Store::Surface {
            area: 0.5,
            level: 2.0,
            temperature: WARM,
        },
    );
    let out = net.open_end("out", net.ambient, WARM);
    net.link(
        "hole",
        tank,
        out,
        Part::Restriction(Restriction::hole(5e-4)),
    );
    let r = over(&net, 400.0, 40, Start::AsGiven);
    let g = crate::model::GRAVITY;
    for m in &r.moments {
        let level = (m.nodes[tank].pressure - net.ambient) / (998.0 * g);
        let root = 2f64.sqrt() - 5e-4 / 0.5 * (g / 2.0).sqrt() * m.time;
        near(level, root * root, 0.003);
    }
}

/// Water in two standing pipes joined at the bottom swings with
/// ω² = g A / L (1/A₁ + 1/A₂).
#[test]
fn water_swings_between_two_tanks() {
    let mut net = water();
    let area = 0.02;
    let tank = |level| Store::Surface {
        area,
        level,
        temperature: WARM,
    };
    let a = net.node("left", tank(1.2));
    let b = net.node("right", tank(1.0));
    let pipe = Passage::tube(5.0, 0.1);
    let omega = (9.80665 * pipe.area / 5.0 * 2.0 / area).sqrt();
    net.link("pipe", a, b, Part::Passage(pipe));
    let period = 2.0 * PI / omega;
    let r = over(&net, period, 80, Start::AsGiven);
    let level = |k: usize| (r.moments[k].nodes[a].pressure - net.ambient) / (998.0 * 9.80665);
    println!("{} {} {}", level(20), level(40), level(80));
    // A quarter: even. A half: over on the other side, all but friction.
    assert!((level(20) - 1.1).abs() < 0.01);
    assert!((1.0..1.02).contains(&level(40)));
    assert!((1.17..1.2).contains(&level(80)));
}

/// Water in a long pipe takes its time to start: m = m∞ tanh(t / τ) with
/// losses by the square of the flow, τ = L m∞ / (A Δp).
#[test]
fn a_long_pipe_starts_slowly() {
    let mut net = water();
    let a = net.open_end("main", 3e5, WARM);
    let b = net.open_end("out", 1e5, WARM);
    let pipe = Passage {
        // As good as no wall friction: the loss is that of the fittings.
        diameter: 5.0,
        loss: 40.0,
        ..Passage::tube(200.0, 0.05)
    };
    let area = pipe.area;
    net.link("pipe", a, b, Part::Passage(pipe));
    let end = settled(&net).links[0].mass;
    let time = 200.0 * end / (area * 2e5);
    let r = over(&net, 3.0 * time, 30, Start::AsGiven);
    for m in &r.moments[3..] {
        near(m.links[0].mass, end * (m.time / time).tanh(), 0.03);
    }
}

/// A valve closes at once at the end of a pipe: the pressure rises by
/// density times wave speed times the speed lost (Joukowsky).
#[test]
fn a_water_hammer() {
    let mut net = water();
    net.waves = true;
    let a = net.open_end("main", 5e5, WARM);
    let valve = net.joint("valve");
    let b = net.open_end("out", 1e5, WARM);
    let pipe = Passage::tube(100.0, 0.05);
    let area = pipe.area;
    net.passage("pipe", a, valve, &pipe, 20);
    net.link(
        "tap",
        valve,
        b,
        Part::Restriction(Restriction {
            opening: Curve::new(vec![[0.0, 1.0], [0.01, 1.0], [0.01, 0.0]]).unwrap(),
            ..Restriction::hole(2e-5)
        }),
    );
    let sound = (2.2e9f64 / 998.0).sqrt();
    // Half of the time a wave needs there and back after the closing.
    let time = 0.01 + 100.0 / sound;
    let asked = Run {
        how: How::OverTime(Start::Settled),
        time,
        kept: 60,
        error: 1e-3,
    };
    let r = run(&net, &asked, &mut |_| true).unwrap();
    let speed = r.moments[0].links[0].mass / (998.0 * area);
    let before = r.moments[0].nodes[valve].pressure;
    let last = &r.moments[40..];
    let mean = last.iter().map(|m| m.nodes[valve].pressure).sum::<f64>() / last.len() as f64;
    println!("{speed} m/s, {before} to {mean}, {} steps", r.steps);
    near(mean - before, 998.0 * sound * speed, 0.05);
}

/// A cooling circuit: a pump sends water through a warm part and a cooler
/// with air outside; a small tank keeps the pressure.
#[test]
fn a_cooling_circuit() {
    let mut net = water();
    let tank = net.node(
        "tank",
        Store::Cushion {
            volume: 2e-3,
            filled_to: 1.2e5,
            exponent: 1.0,
            pressure: 1.5e5,
            temperature: WARM,
        },
    );
    let [cold, hot, back] = ["cold", "hot", "back"].map(|n| net.joint(n));
    let pump = PumpCurve::rated(6e-4, 60.0, 0.55, 300.0).unwrap();
    net.link(
        "pump",
        back,
        cold,
        Part::Pump(PumpPart {
            curve: pump,
            turn: hold(300.0),
        }),
    );
    net.link(
        "warm part",
        cold,
        hot,
        Part::Heater(Heater {
            passage: Passage::fitting(0.02, 8.0),
            warmth: Warmth::Power(Curve::constant(5000.0)),
            control: None,
        }),
    );
    let cooler = Passage {
        wall: Some(Wall {
            transfer: 600.0,
            outside: WARM,
        }),
        ..Passage::tube(6.0, 0.015)
    };
    let inside = PI * 0.015 * 6.0;
    net.link("cooler", hot, back, Part::Passage(cooler));
    net.link(
        "branch",
        tank,
        back,
        Part::Passage(Passage::tube(0.3, 0.01)),
    );
    let m = settled(&net);
    balanced(&m);
    let flow = m.links[0].mass;
    let t = |n: usize| m.nodes[n].temperature;
    println!("{flow} kg/s, {} K before, {} K behind", t(cold), t(hot));
    near(m.nodes[tank].pressure, 1.5e5, 1e-6);
    assert!(m.links[3].mass.abs() < 1e-6);
    // The part warms the water by its heat; the cooler takes that and the
    // work of the pump out again.
    near(t(hot) - t(cold), 5000.0 / (flow * 4182.0), 0.02);
    let shaft = m.links[0].machine.unwrap().power();
    near(-m.links[2].heat, 5000.0 + shaft, 1e-3);
    let left = (-600.0 * inside / (flow * 4182.0)).exp();
    near((t(back) - WARM) / (t(hot) - WARM), left, 0.02);
    near(m.links[0].machine.unwrap().efficiency, 0.55, 0.3);
}

/// A thermostat: a valve by-passes the cooler so that the water stays at
/// 60 °C, whatever the heat; the controller finds the opening.
#[test]
fn a_thermostat_keeps_the_temperature() {
    let mut net = water();
    let supply = net.open_end("supply", 3e5, WARM);
    let hot = net.joint("hot");
    let drain = net.open_end("drain", 1e5, WARM);
    net.controls.push(Control {
        name: "thermostat".into(),
        senses: Sense::Temperature(hot),
        target: Curve::constant(333.15),
        // Opens when it is too warm.
        band: -30.0,
        reset: Some(2.0),
        start: 0.5,
    });
    net.link(
        "valve",
        supply,
        hot,
        Part::Restriction(Restriction {
            control: Some(0),
            ..Restriction::hole(3e-5)
        }),
    );
    let load = Curve::new(vec![[0.0, 2e4], [30.0, 2e4], [31.0, 4e4], [90.0, 4e4]]).unwrap();
    net.nodes[hot].store = Store::Filled {
        volume: 5e-4,
        pressure: 1.2e5,
        temperature: WARM,
    };
    net.link(
        "warm part",
        hot,
        drain,
        Part::Passage(Passage::fitting(0.02, 5.0)),
    );
    // The heat goes in on a side way that a small pump keeps moving.
    let warm = net.node("jacket", Store::None);
    net.link(
        "heater",
        hot,
        warm,
        Part::Heater(Heater {
            passage: Passage::fitting(0.02, 1.0),
            warmth: Warmth::Power(load),
            control: None,
        }),
    );
    let pump = PumpCurve::rated(4e-4, 20.0, 0.5, 300.0).unwrap();
    net.link(
        "stirrer",
        warm,
        hot,
        Part::Pump(PumpPart {
            curve: pump,
            turn: hold(300.0),
        }),
    );
    let r = over(&net, 90.0, 90, Start::AsGiven);
    for k in [29, 89, 90] {
        let m = &r.moments[k];
        println!("{} s: {} K", m.time, m.nodes[hot].temperature);
        assert!((m.nodes[hot].temperature - 333.15).abs() < 0.5);
    }
    // Twice the heat needs twice the water, the stirrer aside.
    let flows = [29, 90].map(|k| r.moments[k].links[0].mass);
    near(flows[1] / flows[0], 2.0, 0.02);
    near(flows[1], 4e4 / (4182.0 * 40.0), 0.03);
}

/// An accumulator of a hydraulic line: the gas follows p V = constant while
/// oil is pressed in.
#[test]
fn an_accumulator_takes_oil() {
    let mut net = Network::new(Substance::Liquid(Liquid::HYDRAULIC_OIL));
    let acc = net.node(
        "accumulator",
        Store::Cushion {
            volume: 1e-3,
            filled_to: 1e7,
            exponent: 1.0,
            pressure: 1.2e7,
            temperature: 313.15,
        },
    );
    let line = net.joint("line");
    net.link(
        "neck",
        line,
        acc,
        Part::Passage(Passage::fitting(0.01, 2.0)),
    );
    // 0.1 litre in two seconds.
    let rho = 870.0 * (1.0 + 1.3e7 / 1.4e9);
    net.sources.push(Source {
        name: "pump".into(),
        node: line,
        flow: Curve::constant(rho * 5e-5),
        temperature: 313.15,
        guest: None,
    });
    let r = over(&net, 2.0, 10, Start::AsGiven);
    let gas = 1e-3 * 10.0 / 12.0;
    let known = 1.2e7 * gas / (gas - 1e-4);
    near(r.moments[10].nodes[acc].pressure, known, 0.004);
}

/// A pump that starts and stops at once pushes oil through two pipes with weight into an
/// accumulator: what a joint gets leaves it at every moment, first by the inertia of the
/// pipes (length over area), and at rest nothing flows.
#[test]
fn a_pump_starts_and_stops_at_once() {
    let mut net = Network::new(Substance::Liquid(Liquid::HYDRAULIC_OIL));
    let line = net.joint("line");
    let acc = net.node(
        "accumulator",
        Store::Cushion {
            volume: 1e-3,
            filled_to: 1.0e7,
            exponent: 1.0,
            pressure: 1.2e7,
            temperature: 293.15,
        },
    );
    for (name, length) in [("short", 1.0), ("long", 3.0)] {
        net.link(name, line, acc, Part::Passage(Passage::tube(length, 0.01)));
    }
    net.sources.push(Source {
        name: "pump".into(),
        node: line,
        flow: Curve::new(vec![[0.0, 0.02], [5.0, 0.02], [5.0, 0.0]]).unwrap(),
        temperature: 293.15,
        guest: None,
    });
    // Slow oil shares itself by one over the length, as the knock does.
    let r = over(&net, 10.0, 100, Start::AsGiven);
    for m in &r.moments[1..=50] {
        near(m.links[0].mass, 0.015, 1e-3);
        near(m.links[1].mass, 0.005, 3e-3);
    }
    let rho = 870.0 * (1.0 + 1.3e7 / 1.4e9);
    let gas = 1e-3 * 10.0 / 12.0;
    let known = 1.2e7 * gas / (gas - 0.1 / rho);
    let end = &r.moments[100];
    near(end.nodes[acc].pressure, known, 0.004);
    assert!(end.links.iter().all(|l| l.mass.abs() < 1e-6));
}

/// A relief valve holds the pressure of a pump whose way is blocked.
#[test]
fn a_relief_valve_opens() {
    let mut net = Network::new(Substance::Liquid(Liquid::HYDRAULIC_OIL));
    let tank = net.open_end("tank", 1.01e5, 313.15);
    let line = net.joint("line");
    net.sources.push(Source {
        name: "pump".into(),
        node: line,
        flow: Curve::constant(0.2),
        temperature: 313.15,
        guest: None,
    });
    net.link(
        "relief",
        line,
        tank,
        Part::Restriction(Restriction {
            relief: crate::part::Relief::Between(1.5e7, 1.7e7),
            ..Restriction::hole(4e-5)
        }),
    );
    let m = settled(&net);
    let p = m.nodes[line].pressure;
    println!("{p}");
    assert!((1.5e7..1.72e7).contains(&p));
    // The oil is warmed by what the valve throttles away.
    let warmer = m.links[0].heat;
    assert_eq!(warmer, 0.0);
    near(m.nodes[tank].temperature - 313.15, p / 870.0 / 1900.0, 0.02);
}

#[test]
fn what_cannot_be_is_told() {
    let mut net = water();
    let a = net.joint("a");
    let b = net.joint("b");
    net.link("pipe", a, b, Part::Passage(Passage::tube(1.0, 0.01)));
    let asked = Run::default();
    let e = run(&net, &asked, &mut |_| true).unwrap_err();
    assert_eq!(e, NetworkError::NoPressure("a".into()));
    net.nodes[a].store = Store::Held {
        pressure: Curve::constant(1e5),
        temperature: Curve::constant(WARM),
    };
    assert_eq!(
        run(&net, &asked, &mut |_| false).unwrap_err(),
        NetworkError::Stopped
    );
    net.links[0].part = Part::Passage(Passage::tube(1.0, 0.0));
    let e = run(&net, &asked, &mut |_| true).unwrap_err();
    assert!(e.to_string().starts_with("pipe: the diameter"));
}
