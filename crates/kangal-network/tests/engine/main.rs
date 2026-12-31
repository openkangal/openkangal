// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small jet engines from a few known values to their running lines, their
//! starts and stops: the network of `kangal-network` with maps `kangal-turbo` makes
//! from the sizes of the wheels.

mod measured;
mod sized;

use kangal_network::part::{Burning, Warmth};
use kangal_network::{
    run, Body, Contact, Curve, Film, Fuel, Gas, Guest, How, Moment, Network, Part, Run, With,
};
use measured::on_the_bench;
use sized::{engine, ROOM};

fn burning(net: &mut Network, course: Curve) {
    let Part::Heater(h) = &mut net.links[1].part else {
        panic!("the second link is the burner");
    };
    if let Warmth::Fuel { flow, .. } = &mut h.warmth {
        *flow = course;
    }
}

/// The burner makes burnt kerosene with its own heat capacity, instead of
/// air that is merely warmed.
fn with_burnt_gas(net: &mut Network) {
    let fuel = Fuel::Kerosene;
    net.guests.push(Guest {
        name: "burnt kerosene".into(),
        fluid: 0,
        gas: Gas::burnt(fuel).unwrap(),
    });
    let Part::Heater(h) = &mut net.links[1].part else {
        panic!("the second link is the burner");
    };
    if let Warmth::Fuel { value, leaves, .. } = &mut h.warmth {
        *value = fuel.lower_heat();
        *leaves = Some(Burning {
            guest: 0,
            air: fuel.air(),
        });
    }
}

/// More fuel at once and less at once: hotter and nearer to surge on the way
/// up than settled, cooler on the way down.
#[test]
fn it_speeds_up_and_slows_down() {
    let mut net = engine(&on_the_bench());
    net.shafts[0].inertia = 2e-5;
    let [low, high] = [60.0, 150.0].map(|g: f64| g / 60_000.0);
    let fuel = vec![
        [0.0, low],
        [0.5, low],
        [0.8, high],
        [6.0, high],
        [6.2, low],
        [14.0, low],
    ];
    burning(&mut net, Curve::new(fuel).unwrap());
    let asked = Run {
        how: How::OverTime(kangal_network::Start::Settled),
        time: 14.0,
        kept: 280,
        error: 1e-3,
    };
    let out = run(&net, &asked, &mut |_| true).unwrap_or_else(|e| panic!("{e}"));
    println!("{} steps", out.steps);
    let at = |t: f64| &out.moments[(t * 20.0) as usize];
    let hottest = |a: f64, b: f64| {
        let own = out.moments.iter().filter(|m| m.time >= a && m.time <= b);
        own.map(|m| m.nodes[2].temperature).fold(0.0, f64::max)
    };
    let (idle, full, again) = (at(0.4), at(6.0), at(14.0));
    let turns = |m: &Moment| m.shafts[0].turns();
    assert!(turns(idle) > 30_000.0);
    assert!(turns(full) > 1.5 * turns(idle));
    assert!((turns(again) / turns(idle) - 1.0).abs() < 0.02);
    assert!(hottest(0.5, 2.0) > full.nodes[2].temperature + 30.0);
    let margin = |m: &Moment| m.links[0].machine.and_then(|w| w.margin).unwrap_or(1.0);
    let least = |a: f64, b: f64| {
        let own = out.moments.iter().filter(|m| m.time >= a && m.time <= b);
        own.map(margin).fold(f64::MAX, f64::min)
    };
    assert!(least(0.5, 2.0) < margin(full).min(margin(idle)));
}

const WHEEL: usize = 0;
const CASING: usize = 1;
const HOUSING: usize = 2;

/// The turbine wheel, the casing and the housing of the bearings. Masses and
/// conductances are guesses of the right size: only what must be so whatever
/// they are is looked at.
fn with_metal(net: &mut Network) {
    // J/K at 460 J/(kg K).
    for (name, holds) in [("wheel", 68.0), ("casing", 200.0), ("housing", 135.0)] {
        net.bodies.push(Body {
            name: name.into(),
            mass: holds / 460.0,
            heat: Curve::constant(460.0),
            start: ROOM.t,
            made: Curve::constant(0.0),
        });
    }
    let mut touch = |body: usize, with: With| {
        net.contacts.push(Contact {
            name: format!("contact {}", net.contacts.len()),
            body,
            with,
        });
    };
    // W/K at the largest flow.
    let stream = |link: usize, conductance: f64| With::Stream {
        link,
        area: 1.0,
        film: Film::WithFlow {
            transfer: conductance,
            flow: on_the_bench().air,
            power: 0.8,
        },
    };
    let body = |other: usize, conductance: f64| With::Body {
        other,
        conductance,
        shines: 0.0,
    };
    let outside = |conductance: f64, shines: f64| With::Outside {
        temperature: Curve::constant(ROOM.t),
        conductance,
        shines,
    };
    touch(WHEEL, stream(2, 25.0));
    touch(CASING, stream(2, 30.0));
    // Air of the compressor cools the housing.
    touch(HOUSING, stream(0, 8.0));
    touch(WHEEL, body(HOUSING, 0.8));
    touch(CASING, body(HOUSING, 0.3));
    touch(CASING, outside(0.5, 0.02));
    touch(HOUSING, outside(0.3, 0.0));
}

/// It runs, the fuel is shut, and the heat of the wheel goes into the
/// bearings, which no air cools any more.
#[test]
fn heat_soaks_back_after_a_stop() {
    let mut net = engine(&on_the_bench());
    with_burnt_gas(&mut net);
    with_metal(&mut net);
    net.shafts[0].inertia = 2e-5;
    // It comes to rest.
    net.shafts[0].friction[0] = 2e-3;
    let full = 150.0 / 60_000.0;
    let stop = 20.0;
    let fuel = vec![[0.0, full], [stop, full], [stop + 0.2, 0.0]];
    burning(&mut net, Curve::new(fuel).unwrap());
    let asked = Run {
        how: How::OverTime(kangal_network::Start::Settled),
        time: 620.0,
        kept: 620,
        error: 1e-3,
    };
    let out = run(&net, &asked, &mut |_| true).unwrap_or_else(|e| panic!("{e}"));
    let metal = |t: f64, b: usize| {
        let after = out.moments.iter().find(|m| m.time >= t - 1e-9);
        after.map(|m| m.bodies[b]).expect("a moment")
    };
    for t in [0.0, 20.0, 30.0, 60.0, 120.0, 300.0, 620.0] {
        let [w, c, h] = [WHEEL, CASING, HOUSING].map(|b| metal(t, b) - 273.15);
        println!("{t:5.0} s: wheel {w:.0}, casing {c:.0}, housing {h:.0} °C");
    }
    // It runs: a flame behind a rotor at rest is a steady state too.
    assert!(out.moments[0].shafts[0].turns() > 60_000.0);
    // Settled it stays so while it runs.
    assert!((metal(stop, HOUSING) - metal(0.0, HOUSING)).abs() < 2.0);
    let gas = out.moments[0].nodes[2].temperature;
    assert!(metal(0.0, WHEEL) < gas && metal(0.0, WHEEL) > 0.8 * gas);
    // At rest, and the housing warmer than it ever was.
    let last = out.moments.last().unwrap();
    assert!(last.shafts[0].turns() < 500.0);
    let housing = out.moments.iter().map(|m| (m.bodies[HOUSING], m.time));
    let (hottest, when) = housing.fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a });
    assert!(hottest > metal(0.0, HOUSING) + 30.0, "{hottest}");
    assert!(when > stop + 20.0 && when < 620.0, "{when}");
    assert!(metal(620.0, WHEEL) < metal(stop, WHEEL) - 100.0);
}
