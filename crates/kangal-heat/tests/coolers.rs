// SPDX-License-Identifier: AGPL-3.0-or-later
//! Legs of coolers and generators by current against closed forms
//! (docs/design/heat.md, "Coolers and generators by current").

mod common;

use common::*;
use kangal_heat::electric::*;
use kangal_heat::*;

/// V/K, mW/(mm K), S/mm; mm, mm², K.
const SEEBECK: f64 = 2e-4;
const CONDUCTS: f64 = 1.5;
const CARRIES: f64 = 100.0;
const LONG: f64 = 1.5;
const SECTION: f64 = 1.96;
const COLD: f64 = 280.0;
const WARM: f64 = 300.0;

const FINE: SolveOptions = SolveOptions {
    settled: 1e-9,
    rounds: 50,
    direct_nodes: 30_000,
    stopped: &kangal_linsolve::never,
};

struct Leg {
    long: f64,
    laws: [Curve; 3],
    /// Of the cold and the warm end; `None`: no heat passes.
    ends: [Option<f64>; 2],
}

fn even(ends: [Option<f64>; 2]) -> Leg {
    Leg {
        long: LONG,
        laws: [SEEBECK, CONDUCTS, CARRIES].map(Curve::constant),
        ends,
    }
}

/// `current` goes in at the cold end.
fn run(leg: &Leg, current: f64) -> HeatedState {
    let mesh = block([0.0; 3], [leg.long, 1.4, 1.4], [4, 1, 1], true);
    let [seebeck, conducts, carries] = leg.laws.clone();
    let mut material = HeatMaterial::new(1.0);
    material.conductivity = Conductivity::Same(conducts);
    let ends = ["x0", "x1"].into_iter().zip(leg.ends);
    let held = ends.filter_map(|(set, t)| Some(act(set, 0, set, held(t?))));
    let model = HeatModel {
        bodies: vec![body("Leg", mesh, material)],
        conditions: held.collect(),
        ..HeatModel::default()
    };
    let terminal = |set: &str, drive| Terminal {
        name: set.into(),
        faces: vec![Face::new(0, set)],
        drive,
    };
    let circuit = Circuit {
        conductivity: vec![Some(carries)],
        terminals: vec![
            terminal("x0", Drive::CurrentAtOneVoltage(current.into())),
            terminal("x1", Drive::Voltage(0.0.into())),
        ],
        contacts: Vec::new(),
        seebeck: vec![Some(seebeck)],
    };
    kangal_heat::electric::steady(&model, &circuit, &FINE).expect("a state")
}

#[test]
fn a_leg_takes_heat_from_its_cold_end() {
    let leg = even([Some(COLD), Some(WARM)]);
    for (current, taken, power) in [
        (2.0, 0.057_493_877_6, 0.038_612_244_9),
        (7.317_333_333, 0.165_685_333_3, 0.439_04),
    ] {
        let r = run(&leg, current);
        near(r.heat.flows.conditions[0], 1e3 * taken, 1e-8);
        near(r.electric.power, power, 1e-8);
        near(r.heat.flows.conditions[1], -1e3 * (taken + power), 1e-8);
        near(r.heat.flows.current, 1e3 * power, 1e-8);
        let even = current / SECTION;
        assert!(r.electric.density[0]
            .iter()
            .all(|d| (d[0] / even - 1.0).abs() < 1e-6));
    }
}

/// With nothing to cool the cold end gets as cold as it can; there the heat the
/// current brings answers the temperature most.
#[test]
fn the_cold_end_settles_by_itself() {
    let resistance = LONG / (CARRIES * SECTION);
    let leads = 1e-3 * CONDUCTS * SECTION / LONG;
    for current in [2.0, 5.0, 7.0] {
        let r = run(&even([None, Some(WARM)]), current);
        let cold =
            (leads * WARM + 0.5 * current * current * resistance) / (SEEBECK * current + leads);
        let mesh = block([0.0; 3], [LONG, 1.4, 1.4], [4, 1, 1], true);
        let end = mesh.nodes.iter().position(|p| p[0] == 0.0).unwrap();
        near(r.heat.temperature[0][end], cold, 1e-8);
    }
}

#[test]
fn a_slope_of_the_temperature_gives_a_voltage() {
    let r = run(&even([Some(COLD), Some(WARM)]), 0.0);
    near(r.electric.levels[0], SEEBECK * (WARM - COLD), 1e-8);
    // 0.2 A against the voltage: a generator.
    let back = run(&even([Some(COLD), Some(WARM)]), -0.2);
    assert!(back.electric.power < 0.0);
    near(back.electric.power, 1e-3 * back.heat.flows.current, 1e-6);
}

/// Values of a real leg that change with the temperature, both ends at 50 °C.
#[test]
fn values_may_change_with_the_temperature() {
    let table = |a: f64, b: f64, c: f64, by: f64| {
        let points = (0..=400).map(|i| {
            let t = -50.0 + 0.5 * f64::from(i);
            [t + 273.15, by * (a + b * t + c * t * t)]
        });
        Curve::new(points.collect()).unwrap()
    };
    let leg = Leg {
        long: 1.14,
        laws: [
            table(1.988e-4, 3.353e-7, -7.521e-10, 1.0),
            table(1.663, -3.58e-3, 3.195e-5, 1.0),
            table(1.096e5, -5.59e2, 2.498, 1e-3),
        ],
        ends: [Some(323.15); 2],
    };
    let r = run(&leg, 8.7);
    near(254e-3 * r.heat.flows.conditions[0], 88.6943, 3e-4);
    near(254.0 * r.electric.levels[0], 15.377_23, 3e-4);
    let hottest = r.heat.temperature[0].iter().copied().fold(0.0, f64::max);
    near(hottest - 273.15, 74.704, 3e-3);
}
