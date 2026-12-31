// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal that is warmed and cooled, and what follows its temperature.

use super::*;
use crate::part::{Cavity, Follow, Labyrinth, Leak, Passage, Restriction};

fn body(name: &str, mass: f64, start: f64) -> Body {
    Body {
        name: name.into(),
        mass,
        heat: Curve::constant(500.0),
        start,
        made: Curve::constant(0.0),
    }
}

/// A network that has at least a point; nothing flows in it.
fn quiet() -> Network {
    let mut net = Network::new(Substance::Gas(Gas::AIR));
    net.open_end("room", 1e5, WARM);
    net
}

fn touch(net: &mut Network, body: usize, with: With) {
    net.contacts.push(Contact {
        name: "contact".into(),
        body,
        with,
    });
}

/// A lump that cools in air: exp(-t G / C).
#[test]
fn a_lump_cools() {
    let mut net = quiet();
    net.bodies.push(body("lump", 0.2, 600.0));
    let with = With::Outside {
        temperature: Curve::constant(300.0),
        conductance: 2.0,
        shines: 0.0,
    };
    touch(&mut net, 0, with);
    let r = within(&net, 100.0, 20, Start::AsGiven, 1e-5);
    for m in &r.moments {
        near(m.bodies[0] - 300.0, 300.0 * (-m.time * 0.02).exp(), 2e-3);
    }
    // Settled it is as warm as what is around it.
    near(settled(&net).bodies[0], 300.0, 1e-6);
}

/// Two lumps alone: they meet at the mean, by the time of both.
#[test]
fn two_lumps_share_their_heat() {
    let mut net = quiet();
    net.bodies.push(body("hot", 0.1, 900.0));
    net.bodies.push(body("cold", 0.3, 300.0));
    let with = With::Body {
        other: 1,
        conductance: 1.0,
        shines: 0.0,
    };
    touch(&mut net, 0, with);
    let r = over(&net, 200.0, 20, Start::AsGiven);
    let rate = 1.0 / 50.0 + 1.0 / 150.0;
    for m in &r.moments {
        let fades = (-m.time * rate).exp();
        near(m.bodies[0], 450.0 + 450.0 * fades, 2e-3);
        near(m.bodies[1], 450.0 - 150.0 * fades, 2e-3);
    }
}

/// A radiating lump without anything else: 1/T³ grows by 3 σ A t / C towards
/// surroundings near absolute zero.
#[test]
fn a_lump_shines() {
    let mut net = quiet();
    net.bodies.push(body("lump", 0.02, 1200.0));
    let with = With::Outside {
        temperature: Curve::constant(1.0),
        conductance: 0.0,
        shines: 0.001,
    };
    touch(&mut net, 0, with);
    let r = over(&net, 100.0, 10, Start::AsGiven);
    let last = r.moments.last().unwrap();
    let cubes = 1200f64.powi(-3) + 3.0 * 5.670_374e-8 * 0.001 * 100.0 / 10.0;
    near(last.bodies[0], cubes.powf(-1.0 / 3.0), 2e-3);
}

/// A warm wall along a stream of water: the time it cools in is C over
/// ṁ cp (1 - exp(-h A / ṁ cp)), and the water carries off what it loses.
#[test]
fn a_wall_warms_a_stream() {
    let mut net = Network::new(Substance::Liquid(Liquid::WATER));
    let a = net.joint("in");
    let b = net.joint("warm");
    let c = net.open_end("out", 1e5, WARM);
    net.sources.push(Source {
        name: "water".into(),
        node: a,
        flow: Curve::constant(0.02),
        temperature: WARM,
        guest: None,
    });
    let way = || Part::Passage(Passage::tube(0.5, 0.01));
    let link = net.link("pipe", a, b, way());
    net.link("end", b, c, way());
    net.bodies.push(body("wall", 1.0, 353.15));
    let with = With::Stream {
        link,
        area: 0.1,
        film: Film::Even(1000.0),
    };
    touch(&mut net, 0, with);
    let r = within(&net, 10.0, 10, Start::AsGiven, 1e-5);
    let carried = 0.02 * 4182.0;
    let passes = carried * (1.0 - f64::exp(-100.0 / carried));
    for m in &r.moments[1..] {
        near(
            m.bodies[0] - WARM,
            60.0 * (-m.time * passes / 500.0).exp(),
            3e-3,
        );
        let warmer = m.nodes[b].temperature - WARM;
        near(m.contacts[0], carried * warmer, 2e-3);
    }
}

/// After the stop nothing flows any more: the heat of the hot end goes into
/// the cold one, which is hottest some time later.
#[test]
fn heat_soaks_back() {
    let mut net = Network::new(Substance::Gas(Gas::AIR));
    let hold = |times: &[[f64; 2]]| Curve::new(times.to_vec()).unwrap();
    let store = |t: f64| Store::Held {
        pressure: hold(&[[0.0, 1.2e5], [60.0, 1.2e5], [61.0, 1e5]]),
        temperature: Curve::constant(t),
    };
    let hot = net.node("hot gas", store(1000.0));
    let cold = net.node("cold air", store(300.0));
    let out = net.open_end("out", 1e5, 300.0);
    let hole = || Part::Restriction(Restriction::hole(1e-4));
    let first = net.link("hot", hot, out, hole());
    let second = net.link("cold", cold, out, hole());
    net.bodies.push(body("wheel", 0.1, 300.0));
    net.bodies.push(body("bearing", 0.1, 300.0));
    let by = |link| With::Stream {
        link,
        area: 0.01,
        film: Film::WithFlow {
            transfer: 800.0,
            flow: 0.02,
            power: 0.8,
        },
    };
    touch(&mut net, 0, by(first));
    touch(&mut net, 1, by(second));
    let with = With::Body {
        other: 1,
        conductance: 0.5,
        shines: 0.0,
    };
    touch(&mut net, 0, with);
    let r = over(&net, 400.0, 100, Start::AsGiven);
    let at = |t: f64| &r.moments[(t / 4.0) as usize].bodies;
    let hottest = r.moments.iter().map(|m| m.bodies[1]).fold(0.0, f64::max);
    println!("{:?} {:?} {hottest}", at(60.0), at(400.0));
    assert!(at(60.0)[0] > at(60.0)[1] + 100.0);
    assert!(hottest > at(60.0)[1] + 50.0);
    // What is left is shared, but for the last second of flow.
    let mean = 0.5 * (at(64.0)[0] + at(64.0)[1]);
    near(at(400.0)[0], mean, 0.03);
}

/// Metal between the streams of an exchanger changes nothing when settled,
/// and holds back a warmer stream at first.
#[test]
fn an_exchanger_with_metal() {
    let settled_with = |metal: bool, run: Option<f64>| {
        let mut net = Network::new(Substance::Liquid(Liquid::WATER));
        let mut links = [0; 2];
        let mut behind = [0; 2];
        for (i, (flow, warm)) in [(0.1, 360.0), (0.2, 300.0)].into_iter().enumerate() {
            let before = net.joint("before");
            behind[i] = net.joint("behind");
            let end = net.open_end("end", 1e5, 300.0);
            net.sources.push(Source {
                name: "stream".into(),
                node: before,
                flow: Curve::constant(flow),
                temperature: warm,
                guest: None,
            });
            let way = || Part::Passage(Passage::fitting(0.03, 1.0));
            links[i] = net.link("side", before, behind[i], way());
            net.link("outlet", behind[i], end, way());
        }
        if metal {
            net.bodies.push(body("plates", 5.0, 300.0));
        }
        net.exchangers.push(Exchanger {
            name: "cooler".into(),
            links,
            conductance: 800.0,
            films: None,
            arrangement: Arrangement::Counter,
            body: metal.then_some(0),
        });
        let m = match run {
            Some(time) => over(&net, time, 10, Start::AsGiven).moments[1].clone(),
            None => settled(&net),
        };
        (m.exchangers[0], m.nodes[behind[1]].temperature)
    };
    let without = settled_with(false, None);
    let with = settled_with(true, None);
    near(with.0, without.0, 1e-6);
    near(with.1, without.1, 1e-6);
    let early = settled_with(true, Some(1.0));
    assert!(early.0 < 0.5 * without.0, "{early:?} {without:?}");
    let late = settled_with(true, Some(1000.0));
    near(late.0, without.0, 1e-3);
}

/// A seal whose rotor grows with speed and heat passes as much as one with
/// that clearance; the same heat in both parts changes nothing.
#[test]
fn a_seal_closes_with_the_heat_of_its_rotor() {
    let leak = |clearance: f64, follows: Option<Follow>, warm: [f64; 2]| {
        let mut net = Network::new(Substance::Gas(Gas::AIR));
        let a = net.open_end("high", 3e5, 400.0);
        let b = net.open_end("low", 1e5, 400.0);
        net.bodies.push(body("rotor", 1.0, warm[0]));
        net.bodies.push(body("housing", 1.0, warm[1]));
        let seal = Labyrinth {
            teeth: 5,
            clearance,
            diameter: 0.1,
            pitch: 0.003,
            discharge: 0.7,
            stepped: true,
            law: Leak::Martin,
            follows,
        };
        net.link("seal", a, b, Part::Labyrinth(seal));
        let m = settled(&net);
        (m.links[0].mass, m.links[0].gap)
    };
    let follows = Some(Follow {
        rotor: Some(0),
        housing: Some(1),
        grows: [6e-7; 2],
        cold: 293.15,
        shaft: None,
        stretch: 0.0,
        least: 1e-5,
    });
    let (cold, none) = leak(3e-4, None, [600.0, 600.0]);
    assert_eq!(none, None);
    near(leak(3e-4, follows, [600.0, 600.0]).0, cold, 1e-4);
    let (hot, gap) = leak(3e-4, follows, [700.0, 500.0]);
    near(gap.unwrap(), 1.8e-4, 1e-3);
    near(hot / cold, 0.6, 1e-3);
}

/// Hot gas in the room beside a disc warms it faster when it turns faster.
#[test]
fn a_disc_in_its_room_is_warmed() {
    let settles = |speed: f64| {
        let mut net = Network::new(Substance::Gas(Gas::AIR));
        let a = net.open_end("inner", 3e5, 700.0);
        let b = net.open_end("outer", 2.99e5, 700.0);
        let room = Cavity {
            inner: 0.02,
            outer: 0.1,
            gap: 0.005,
            entering: 0.0,
            turn: Turn::At(Curve::constant(speed)),
            side: 1.0,
            both: false,
        };
        let link = net.link("room", a, b, Part::Cavity(room));
        net.bodies.push(body("disc", 1.0, 300.0));
        let with = With::Stream {
            link,
            area: 0.0,
            film: Film::Disc,
        };
        touch(&mut net, 0, with);
        let r = over(&net, 1.0, 10, Start::AsGiven);
        r.moments.last().unwrap().bodies[0] - 300.0
    };
    let (slow, fast) = (settles(300.0), settles(1200.0));
    assert!(slow > 0.0 && fast > 1.5 * slow, "{slow} {fast}");
}
