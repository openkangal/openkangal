// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cylinders against closed cycles, and against a sum of small steps made apart from this code
//! (docs/design/cylinder.md, "Known answers"). Bore and stroke 86 mm, rod 143 mm, volumes 10 to
//! 1, a gas of 287 J/(kg K) and 1.35, shut from bottom to bottom from 1 bar and 330 K on.

use super::walls::film;
use super::*;
use crate::{Feed, Fuel};
use std::f64::consts::PI;

const HEATS: f64 = 1.35;
const DEGREE: f64 = PI / 180.0;
/// J of the fuel.
const HEAT: f64 = 1000.0;

fn close(got: f64, want: f64, part: f64, what: &str) {
    let off = (got - want).abs();
    assert!(off <= part * want.abs(), "{what}: {got} is not {want}");
}

fn crank() -> Crank {
    Crank {
        bore: 0.086,
        stroke: 0.086,
        rod: 0.143,
        squeeze: 10.0,
    }
}

fn fire(from: f64, lasts: f64) -> Fire {
    Fire {
        from: from * DEGREE,
        lasts: lasts * DEGREE,
        bend: [5.0, 2.0],
        second: None,
    }
}

fn plain(fire: Option<Fire>, zones: Zones, step: f64) -> Cylinder {
    let mass = 1e5 * crank().volume(PI) / (287.0 * 330.0);
    Cylinder {
        crank: crank(),
        speed: 100.0 * PI,
        charge: Charge::plain(287.0, HEATS, HEAT / mass),
        fire,
        zones,
        walls: None,
        over: Over::Shut {
            from: -PI,
            to: PI,
            pressure: 1e5,
            temperature: 330.0,
            left: 0.0,
        },
        nitric: false,
        step: step * DEGREE,
    }
}

fn ran(of: &Cylinder) -> Ran {
    run(of, &|| true).unwrap()
}

#[test]
fn the_crank_moves_the_piston() {
    let c = crank();
    close(c.volume(0.5 * PI), 343.728_698e-6, 1e-8, "the volume");
    close(c.slope(0.5 * PI), 249.778_607e-6, 1e-8, "its slope");
    close(c.volume(PI) / c.volume(0.0), 10.0, 1e-12, "the ratio");
}

/// Squeezed and let out again, and with all heat at the top.
#[test]
fn closed_cycles() {
    let cold = ran(&plain(None, Zones::One, 0.5));
    close(cold.mass, 0.586_066e-3, 1e-6, "the gas");
    close(
        cold.top().pressure,
        22.387_211e5,
        1e-6,
        "the top without fire",
    );
    assert!(cold.work.abs() < 1e-3, "{}", cold.work);
    let at_once = ran(&plain(Some(fire(0.0, 0.1)), Zones::One, 0.5));
    // `Q (1 - mean of (V / V0)^(κ-1))` over the heat as it comes, in the 0.1 degrees too.
    close(at_once.work, 553.315_985, 1e-6, "all heat at the top");
    let ideal = HEAT * (1.0 - 10f64.powf(1.0 - HEATS));
    close(at_once.work, ideal, 1e-5, "the closed cycle");
}

#[test]
fn a_fire_that_takes_its_time() {
    let r = ran(&plain(Some(fire(-20.0, 50.0)), Zones::One, 0.5));
    close(r.work, 537.959_78, 1e-5, "the work");
    close(r.top().pressure, 59.2893e5, 1e-4, "the top");
    close(r.top().angle / DEGREE, 13.5, 1e-6, "its angle");
    close(r.heat, HEAT, 1e-9, "the heat");
}

#[test]
fn a_fire_between_walls() {
    let walls = Walls {
        head: 450.0,
        piston: 450.0,
        sleeve: 450.0,
        times: 1.0,
        shut_in: HEATS,
    };
    let mut c = plain(Some(fire(-20.0, 50.0)), Zones::One, 0.1);
    c.walls = Some(walls);
    let r = ran(&c);
    close(r.work, 489.744_531, 1e-4, "the work");
    close(r.to_walls, 123.574_806, 1e-4, "the heat to the walls");
    close(r.top().pressure, 57.974_887e5, 1e-4, "the top");
    close(
        r.work / c.crank.swept(),
        9.803_572e5,
        1e-4,
        "the mean pressure",
    );
    close(film(50e5, 2000.0, 20.0, 0.086), 814.345, 1e-6, "the law");
    // Two zones share the walls: near the same.
    c.zones = Zones::Two;
    close(ran(&c).work, r.work, 0.05, "with two zones");
}

/// Degrees, bar, burnt share, K of the fresh and of the burnt gas.
const APART: [[f64; 5]; 3] = [
    [-10.0, 22.283_040, 0.039_477, 737.8852, 2327.1529],
    [0.0, 40.003_421, 0.275_709, 858.7613, 2532.0913],
    [10.0, 57.765_779, 0.664_884, 944.5900, 2645.5169],
];

#[test]
fn two_zones_and_a_knock() {
    let c = plain(Some(fire(-20.0, 50.0)), Zones::Two, 0.25);
    let r = ran(&c);
    let at = |deg: f64| {
        let own = r
            .course
            .iter()
            .find(|p| (p.angle / DEGREE - deg).abs() < 1e-6);
        *own.unwrap()
    };
    for [deg, bar, share, fresh, burnt] in APART {
        let p = at(deg);
        close(p.pressure, 1e5 * bar, 1e-6, "the pressure");
        close(p.share, share, 1e-4, "the burnt share");
        close(p.fresh.unwrap(), fresh, 1e-6, "the fresh gas");
        close(p.burnt.unwrap(), burnt, 1e-5, "the burnt gas");
    }
    let last = at(30.0);
    close(last.pressure, 40.439_197e5, 1e-6, "the pressure at the end");
    close(
        last.burnt.unwrap(),
        2366.0515,
        1e-5,
        "the burnt gas at the end",
    );
    // A wait made up for the test: no fuel. Both gases are alike here, so the pressure is known
    // in closed form and the sum of `dt / wait` reaches 1 at -7.417 degrees.
    let k = knock(&c, &r, &Waits::Law([1e-6, 1.5, 8000.0]));
    let [angle, left] = k.at.unwrap();
    assert!((angle / DEGREE + 7.417).abs() < 0.01, "{}", angle / DEGREE);
    close(left, 1.0 - 0.077, 1e-3, "what is not burnt");
    let slow = knock(&c, &r, &Waits::Law([1e-3, 1.5, 8000.0]));
    assert!(slow.at.is_none() && slow.sum < 1.0);
}

/// The same law as a table, straight in its logarithms.
#[test]
fn a_table_of_waits_meets_its_law() {
    let law = Waits::Law([1e-6, 1.5, 8000.0]);
    let pressures: Vec<f64> = [10e5f64, 30e5, 90e5].map(f64::ln).to_vec();
    let colds = vec![1.0 / 1100.0, 1.0 / 900.0, 1.0 / 700.0];
    let own = |p: &f64| {
        colds
            .iter()
            .map(|c| law.at(p.exp(), 1.0 / c).ln())
            .collect()
    };
    let waits = pressures.iter().map(own).collect();
    let table = Waits::Table {
        pressures,
        colds,
        waits,
    };
    for [p, t] in [[20e5, 800.0], [90e5, 1100.0], [5e5, 650.0], [100e5, 1200.0]] {
        close(table.at(p, t), law.at(p, t), 1e-9, "the wait");
    }
}

#[test]
fn gas_through_a_valve() {
    let air = |bar: f64| [1e5 * bar, 300.0, 287.0, 1.4];
    close(
        pours(1e-4, air(2.0), 1e5),
        0.046_671_171,
        1e-7,
        "at its fastest",
    );
    close(pours(1e-4, air(2.0), 1.8e5), 0.028_803_035, 1e-7, "slower");
    assert_eq!(pours(1e-4, air(2.0), 2e5), 0.0);
    // A tank of 1 l from 10 bar through 0.1 cm² without heat, after 0.05 s: closed.
    let (volume, heats) = (1e-3, 1.4);
    let mut tank = [
        10e5 * volume / (287.0 * 300.0),
        10e5 * volume / (heats - 1.0),
    ];
    let step = 0.05 / 500.0;
    for _ in 0..500 {
        let change = |_: f64, y: &[f64; 2]| {
            let p = y[1] * (heats - 1.0) / volume;
            let t = p * volume / (287.0 * y[0]);
            let flow = pours(1e-5, [p, t, 287.0, heats], 1e5);
            Ok([-flow, -flow * heats / (heats - 1.0) * 287.0 * t])
        };
        tank = steps::stepped(0.0, step, &tank, change).unwrap();
    }
    close(tank[1] * 0.4 / volume, 8.700_111e5, 1e-6, "the tank");
}

fn real(over: Over, fire: Option<Fire>, zones: Zones) -> Cylinder {
    Cylinder {
        charge: Charge::of(&Feed::new(Fuel::Methane, 1.0)).unwrap(),
        over,
        fire,
        zones,
        step: STEP,
        ..plain(None, zones, 0.5)
    }
}

const SHUT_IN: Over = Over::Shut {
    from: -PI,
    to: PI,
    pressure: 1e5,
    temperature: 330.0,
    left: 0.0,
};

/// Without fire and walls the entropy of the gases stays.
#[test]
fn real_gas_is_squeezed_without_loss() {
    let c = real(SHUT_IN, None, Zones::One);
    let r = ran(&c);
    let (top, gas) = (r.top(), &c.charge.fresh);
    close(
        gas.entropy(top.mean, top.pressure),
        gas.entropy(330.0, 1e5),
        1e-8,
        "the entropy",
    );
    assert!(r.work.abs() < 1e-3, "{}", r.work);
    // Its heat capacity grows with the warmth: less pressure than with 1.4.
    assert!((20e5..25.1e5).contains(&top.pressure), "{}", top.pressure);
}

/// All heat at the top, at one volume: the energy of the gas at rest is that before.
#[test]
fn real_gas_burns_to_its_rest() {
    let mut c = real(SHUT_IN, Some(fire(0.0, 0.1)), Zones::Two);
    c.nitric = true;
    let r = ran(&c);
    let before = r.course.iter().rfind(|p| p.angle <= 0.0).unwrap();
    let after = r.course.iter().find(|p| p.share >= 1.0).unwrap();
    let energy = c.charge.fresh.energy(before.mean);
    let volume = after.volume / r.mass;
    let holds = energy + after.pressure * volume;
    let rest = crate::at_enthalpy(&c.charge.gases.unwrap(), holds, after.pressure).unwrap();
    close(
        after.burnt.unwrap(),
        rest.temperature,
        1e-3,
        "the burnt gas",
    );
    let own = rest.mixture.amount() * crate::R * rest.temperature / volume;
    close(after.pressure, own, 1e-3, "the pressure");
    // Hotter than at one pressure, and what falls apart keeps it below 3200 K.
    assert!((2700.0..3200.0).contains(&rest.temperature));
    // Real gas gives less than one of 1.35 does.
    assert!(
        r.work < 0.5 * r.heat && r.work > 0.38 * r.heat,
        "{}",
        r.work / r.heat
    );
    let oxide = r.nitric.unwrap();
    assert!((1e-4..2e-2).contains(&oxide), "{oxide}");
}

fn valve(opens: f64, closes: f64) -> Valve {
    Valve {
        across: 0.045,
        lift: 0.011,
        opens: opens * DEGREE,
        closes: closes * DEGREE,
        counts: 0.7,
    }
}

fn breathing() -> Breathing {
    Breathing {
        pressure: 1e5,
        temperature: 300.0,
        behind: 1.05e5,
        intake: valve(350.0, 580.0),
        exhaust: valve(130.0, 370.0),
    }
}

/// What goes in comes out, gas and energy, once cycles repeat.
#[test]
fn a_whole_cycle_keeps_gas_and_energy() {
    let mut c = real(
        Over::Whole(breathing()),
        Some(fire(-20.0, 50.0)),
        Zones::Two,
    );
    c.walls = Some(Walls {
        head: 480.0,
        piston: 500.0,
        sleeve: 420.0,
        times: 1.0,
        shut_in: Walls::SHUT_IN,
    });
    let r = ran(&c);
    let f = r.flowed.unwrap();
    assert!(r.cycles > 2 && (0.6..1.1).contains(&f.filled), "{f:?}");
    assert!((0.01..0.2).contains(&r.left), "{}", r.left);
    let part = 1.0 - f.passed / f.taken;
    let smoke = c.charge.fresh.with(&c.charge.burnt, part);
    let enters = f.taken * c.charge.fresh.enthalpy(300.0);
    let leaves = f.taken * smoke.enthalpy(f.warm);
    let off = enters - leaves - r.work - r.to_walls;
    assert!(off.abs() < 3e-3 * r.heat, "{off} of {}", r.heat);
    assert!((800.0..1500.0).contains(&f.warm), "{}", f.warm);
}

/// Without fire, through wide valves, it holds the gas before the intake at the bottom.
#[test]
fn a_slow_engine_fills_itself() {
    let mut own = breathing();
    own.behind = 1e5;
    own.intake = valve(360.0, 540.0);
    own.exhaust = valve(180.0, 360.0);
    let mut c = real(Over::Whole(own), None, Zones::One);
    c.speed = 50.0;
    let r = ran(&c);
    close(r.flowed.unwrap().filled, 10.0 / 9.0, 0.01, "how full it is");
    assert!(r.left < 1e-3);
}

#[test]
fn what_cannot_be_is_refused() {
    let good = plain(Some(fire(-20.0, 50.0)), Zones::One, 0.5);
    assert_eq!(good.check(), Ok(()));
    let mut bad = good;
    bad.crank.rod = 0.04;
    assert!(bad.check().is_err());
    // It still burns when the exhaust opens.
    let mut bad = good;
    bad.fire = Some(fire(-20.0, 250.0));
    assert!(bad.check().is_err());
    let mut late = breathing();
    late.exhaust = valve(130.0, 600.0);
    let bad = real(Over::Whole(late), None, Zones::One);
    assert!(bad.check().is_err());
    assert_eq!(run(&good, &|| false), Err(BurnError::Stopped));
}
