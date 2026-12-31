// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads that follow a temperature, and what ends a computation, against the
//! closed forms of a small block of one temperature: 500 J/K that loses 2 W/K
//! (docs/design/heat.md, "Regulated heat").

mod common;

use common::*;
use kangal_heat::*;

const ROOM: f64 = 20.0 + ZERO_CELSIUS;

/// A block of 10 mm that conducts so well that it has one temperature, with
/// `stores` J/K, `loses` W/K to a room of 20 °C and `watts` made in it.
fn lumped(stores: f64, loses: f64, strength: Strength) -> HeatModel<'static> {
    let mesh = block([0.0; 3], [10.0; 3], [1, 1, 1], false);
    let own = HeatMaterial::new(1e6).with_capacity(stores);
    let sets = ["x0", "x1", "y0", "y1", "z0", "z1"];
    HeatModel {
        bodies: vec![body("Block", mesh, own)],
        conditions: vec![Condition {
            name: "Room".into(),
            faces: sets.iter().map(|s| Face::new(0, *s)).collect(),
            action: fluid(loses * 1e3 / 600.0, ROOM),
        }],
        sources: vec![HeatSource {
            name: "Heater".into(),
            bodies: vec![0],
            strength,
        }],
        ..HeatModel::default()
    }
}

fn heater(rule: Rule) -> Switch {
    Switch {
        name: "Thermostat".into(),
        feels: Sensor::Point {
            body: 0,
            place: [5.0; 3],
        },
        rule,
        conditions: Vec::new(),
        sources: vec![0],
    }
}

fn band(lag: f64, wait: f64) -> Rule {
    Rule::OnOff(OnOff {
        low: 58.0 + ZERO_CELSIUS,
        high: 62.0 + ZERO_CELSIUS,
        cools: false,
        lag,
        wait,
    })
}

fn watts(q: f64) -> Strength {
    Strength::Total((1e3 * q).into())
}

#[test]
fn a_thermostat_keeps_its_cycle() {
    let mut model = lumped(500.0, 2.0, watts(200.0));
    model.switches = vec![heater(band(0.0, 0.0))];
    let mut time = span(400.0, ROOM);
    time.size.accuracy = Some(1e-3);
    let h = run(&model, &time);
    let times = &h.switches[0].times;
    assert!(times.len() > 9, "{times:?}");
    assert!(times[0] == (0.0, true) && !times[1].1);
    near(times[1].0, 136.1818, 2e-3);
    // Whole cycles later on: off, then on again.
    for w in times[1..].windows(2) {
        let want = if w[0].1 { 16.6728 } else { 25.0209 };
        near(w[1].0 - w[0].0, want, 0.01);
    }
    let after = h.steps.iter().filter(|s| s.time > times[1].0);
    for s in after {
        assert!(s.highest < 62.02 + ZERO_CELSIUS && s.lowest > 57.98 + ZERO_CELSIUS);
    }
    // What it made is its power for the time it acted.
    near(h.sources[0], 200e3 * h.switches[0].acted, 1e-6);
}

#[test]
fn a_slow_sensor_lets_it_swing_further() {
    let mut model = lumped(500.0, 2.0, watts(200.0));
    model.switches = vec![heater(band(20.0, 5.0))];
    let mut time = span(1500.0, ROOM);
    time.size.accuracy = Some(5e-3);
    let h = run(&model, &time);
    let late = || h.steps.iter().filter(|s| s.time > 800.0);
    let high = late().map(|s| s.highest).fold(f64::MIN, f64::max) - ZERO_CELSIUS;
    let low = late().map(|s| s.lowest).fold(f64::MAX, f64::min) - ZERO_CELSIUS;
    assert!((high - 67.00).abs() < 0.2, "{high}");
    assert!((low - 54.46).abs() < 0.2, "{low}");
}

/// Without time a thermostat has the share that keeps the middle: 80 W of 200.
#[test]
fn a_steady_thermostat_has_its_mean() {
    let mut model = lumped(500.0, 2.0, watts(200.0));
    model.switches = vec![heater(band(0.0, 0.0))];
    let s = solve(&model);
    near(s.shares[0], 0.4, 1e-4);
    near(s.temperature[0][0], 60.0 + ZERO_CELSIUS, 1e-5);
    near(s.flows.sources[0], 80e3, 1e-4);
    // One that is too weak stays on.
    model.sources[0].strength = watts(50.0);
    let s = solve(&model);
    assert_eq!(s.shares[0], 1.0);
    near(s.temperature[0][0], 45.0 + ZERO_CELSIUS, 1e-6);
}

/// 40 W that grow by 0.4 % for each K, over a loss of 0.5 W/K.
#[test]
fn heat_that_grows_with_its_own_warmth() {
    let at = |c: f64| [c + ZERO_CELSIUS, 40e3 * (1.0 + 0.004 * (c - 20.0))];
    let table = Curve::new(vec![at(0.0), at(300.0)]).unwrap();
    let model = lumped(500.0, 0.5, Strength::ByTemperature(table));
    let s = solve(&model);
    near(s.temperature[0][0], 137.647_059 + ZERO_CELSIUS, 2e-6);
    near(s.flows.sources[0], 0.5e3 * 117.647_059, 1e-5);
    assert!(s.notes.is_empty(), "{:?}", s.notes);
}

/// Cut back from 50 W at 80 °C to none at 100 °C; plain rounds would jump
/// between 20 and 120 °C for ever. The same by a table felt at a place.
#[test]
fn heat_that_is_cut_back_settles_on_its_slope() {
    let cut = |most: f64| {
        let points = vec![[80.0 + ZERO_CELSIUS, most], [100.0 + ZERO_CELSIUS, 0.0]];
        Curve::new(points).unwrap()
    };
    let own = lumped(500.0, 0.5, Strength::ByTemperature(cut(50e3)));
    let mut felt = lumped(500.0, 0.5, watts(50.0));
    felt.switches = vec![heater(Rule::By(cut(1.0)))];
    for model in [&own, &felt] {
        let s = solve(model);
        near(s.temperature[0][0], 260.0 / 3.0 + ZERO_CELSIUS, 1e-6);
        near(s.flows.sources[0], 1e5 / 3.0, 1e-4);
    }
    // Over time it comes to the same state.
    let h = run(&felt, &span(5000.0, ROOM));
    let last = h.steps.last().unwrap();
    near(last.highest, 260.0 / 3.0 + ZERO_CELSIUS, 1e-4);
}

/// The block without a thermostat goes to 120 °C with 250 s.
#[test]
fn a_computation_ends_when_nothing_changes_any_more() {
    let model = lumped(500.0, 2.0, watts(200.0));
    let mut time = span(1e5, ROOM);
    time.ends.settled = Some(0.5);
    let h = run(&model, &time);
    let Some(Ended::Settled { time: end, rest }) = h.ended else {
        panic!("{:?}", h.ended);
    };
    let last = h.steps.last().unwrap();
    assert_eq!(last.time, end);
    assert!(rest <= 0.5 && end > 1250.0, "{end}");
    near(last.highest + rest, 120.0 + ZERO_CELSIUS, 5e-4);
    // The last state is kept though nobody asked for its time.
    assert_eq!(h.temperature[0].steps().last().unwrap().value, end);
}

#[test]
fn a_computation_ends_at_a_temperature() {
    let model = lumped(500.0, 2.0, watts(200.0));
    let mut time = span(1e5, ROOM);
    time.keep = Keep::Even(4);
    time.ends.highest = Some(70.0 + ZERO_CELSIUS);
    time.size.accuracy = Some(5e-3);
    let h = run(&model, &time);
    let Some(Ended::Reached { time: end, .. }) = h.ended else {
        panic!("{:?}", h.ended);
    };
    near(end, 250.0 * 2f64.ln(), 2e-3);
    // From above it cools down to it.
    let mut model = lumped(500.0, 2.0, watts(0.0));
    model.sources.clear();
    let mut time = span(1e5, 120.0 + ZERO_CELSIUS);
    time.ends.highest = Some(70.0 + ZERO_CELSIUS);
    time.size.accuracy = Some(5e-3);
    let h = run(&model, &time);
    near(h.steps.last().unwrap().time, 250.0 * 2f64.ln(), 2e-3);
}

#[test]
fn what_cannot_be_regulated_is_refused() {
    let refused = |change: &dyn Fn(&mut HeatModel)| {
        let mut model = lumped(500.0, 2.0, watts(200.0));
        model.switches = vec![heater(band(0.0, 0.0))];
        change(&mut model);
        steady(&model, &SolveOptions::default()).is_err()
    };
    assert!(!refused(&|_| ()));
    assert!(refused(&|m| m.switches[0].sources = vec![7]));
    assert!(refused(&|m| {
        m.switches[0].feels = Sensor::Point {
            body: 0,
            place: [50.0; 3],
        };
    }));
    assert!(refused(&|m| {
        m.switches[0].rule = Rule::OnOff(OnOff {
            low: 340.0,
            high: 340.0,
            cools: false,
            lag: 0.0,
            wait: 0.0,
        });
    }));
    // Nothing else holds the temperature when the room is switched.
    assert!(refused(&|m| m.switches[0].conditions = vec![0]));
}
