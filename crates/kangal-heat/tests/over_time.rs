// SPDX-License-Identifier: AGPL-3.0-or-later
//! Temperatures over time against closed forms and a published benchmark.

mod common;

use common::*;
use kangal_heat::hand::{HalfSpace, LumpedBody};
use kangal_heat::*;

/// Steel, mJ/(mm³·K).
const STEEL: f64 = 7.85e-6 * 460e3;

fn steel(k: f64) -> HeatMaterial {
    HeatMaterial::new(k).with_capacity(STEEL)
}

fn all_around(name: &str, action: FaceAction) -> Condition {
    let sets = ["x0", "x1", "y0", "y1", "z0", "z1"];
    Condition {
        name: name.into(),
        faces: sets.iter().map(|s| Face::new(0, *s)).collect(),
        action,
    }
}

#[test]
fn a_small_block_cools_in_air() {
    let mesh = block([0.0; 3], [10.0; 3], [2, 2, 2], true);
    let model = HeatModel {
        bodies: vec![body("Block", mesh, steel(5000.0))],
        conditions: vec![all_around("Air", fluid(0.1, 300.0))],
        ..HeatModel::default()
    };
    let by_hand = LumpedBody {
        volume: 1000.0,
        surface: 600.0,
        capacity: STEEL,
        conductivity: 5000.0,
        film: 0.1,
        start: 500.0,
        around: 300.0,
    };
    let h = run(&model, &span(120.0, 500.0));
    let worst = h
        .steps
        .iter()
        .map(|s| (s.lowest - by_hand.at(s.time)).abs());
    let worst = worst.fold(0.0, f64::max);
    println!("{} steps, off by {worst:.3} K", h.steps.len());
    assert!(worst < 0.4, "{worst}");
    near(
        h.conditions[0],
        -STEEL * 1000.0 * (500.0 - h.steps[h.steps.len() - 1].lowest),
        1e-3,
    );
    assert_eq!(h.quality.verdict(), Verdict::Good, "{:?}", h.quality);
}

#[test]
fn a_hot_block_radiates_into_the_cold() {
    let mesh = block([0.0; 3], [10.0; 3], [1, 1, 1], true);
    let radiation = FaceAction::Radiation {
        emissivity: 1.0.into(),
        around: 0.0.into(),
    };
    let model = HeatModel {
        bodies: vec![body("Block", mesh, steel(1e5))],
        conditions: vec![all_around("Space", radiation)],
        ..HeatModel::default()
    };
    let h = run(&model, &span(100.0, 1200.0));
    // dT/dt = -a T⁴ gives 1/T³ = 1/T0³ + 3 a t.
    let a = STEFAN_BOLTZMANN * 0.6 / STEEL;
    let exact = |t: f64| (1200f64.powi(-3) + 3.0 * a * t).powf(-1.0 / 3.0);
    let worst = h.steps.iter().map(|s| (s.highest - exact(s.time)).abs());
    let worst = worst.fold(0.0, f64::max);
    println!("{} steps, off by {worst:.3} K", h.steps.len());
    assert!(worst < 3.0, "{worst}");
}

/// A deep bar whose end is suddenly hot: the temperatures of the half space,
/// and no wave ahead of the heat.
#[test]
fn a_sudden_temperature_runs_into_a_thick_body() {
    let law = HalfSpace {
        conductivity: 50.0,
        capacity: STEEL,
        start: 300.0,
        surface: 700.0,
    };
    for parabolic in [true, false] {
        let mesh = block([0.0; 3], [100.0, 4.0, 4.0], [50, 1, 1], parabolic);
        let model = HeatModel {
            bodies: vec![body("Bar", mesh, steel(50.0))],
            conditions: vec![act("Hot", 0, "x0", held(700.0))],
            ..HeatModel::default()
        };
        let mut time = span(30.0, 300.0);
        time.keep = Keep::At(vec![5.0, 10.0, 30.0]);
        let h = run(&model, &time);
        let mut worst = 0f64;
        for (k, s) in h.temperature[0].steps().iter().enumerate() {
            for (n, x) in model.bodies[0].mesh.nodes.iter().enumerate() {
                let t = h.temperature[0].value(k, n, 0);
                worst = worst.max((t - law.at(x[0], s.value)).abs());
            }
        }
        let lowest = h.steps.iter().map(|s| s.lowest).fold(f64::MAX, f64::min);
        println!(
            "parabolic {parabolic}: off by {worst:.2} K, lowest {lowest:.2} K, {} steps, {} made \
             again, heat {:.1} against {:.1}",
            h.quality.steps.expect("steps").steps,
            h.quality.steps.expect("steps").repeated,
            h.conditions[0],
            16.0 * law.taken_up(30.0)
        );
        assert!(worst < 0.01 * 400.0, "{worst}");
        assert!(lowest > 300.0 - 0.005 * 400.0, "{lowest}");
        near(h.conditions[0], 16.0 * law.taken_up(30.0), 0.01);
    }
}

/// NAFEMS T3: 36.60 °C near the end of a bar after 32 s.
#[test]
fn a_bar_whose_end_follows_a_sine() {
    let mesh = block([0.0; 3], [100.0, 10.0, 10.0], [10, 1, 1], true);
    let sine: Vec<[f64; 2]> = (0..=160)
        .map(|i| 0.2 * f64::from(i))
        .map(|t| {
            [
                t,
                ZERO_CELSIUS + 100.0 * (std::f64::consts::PI * t / 40.0).sin(),
            ]
        })
        .collect();
    let model = HeatModel {
        bodies: vec![body(
            "Bar",
            mesh,
            HeatMaterial::new(35.0).with_capacity(7.2e-6 * 440.5e3),
        )],
        conditions: vec![
            act("Cold", 0, "x0", held(ZERO_CELSIUS)),
            act(
                "Wave",
                0,
                "x1",
                FaceAction::Temperature(Amount::Table(sine)),
            ),
        ],
        ..HeatModel::default()
    };
    let mut time = span(32.0, ZERO_CELSIUS);
    time.keep = Keep::At(vec![32.0]);
    let h = run(&model, &time);
    let t = at(
        &model.bodies[0].mesh,
        &h.temperature[0].values(0),
        [80.0, 0.0, 0.0],
    );
    println!(
        "36.60 °C: {:.3} in {} steps",
        t - ZERO_CELSIUS,
        h.steps.len()
    );
    near(t - ZERO_CELSIUS, 36.60, 0.01);
}

#[test]
fn a_heater_that_is_switched_off_and_on() {
    // 100 mW for 10 s, nothing for 10 s, 50 mW until the end.
    let switch = vec![
        [0.0, 100.0],
        [10.0, 100.0],
        [10.0, 0.0],
        [20.0, 0.0],
        [20.0, 50.0],
    ];
    let mesh = block([0.0; 3], [20.0, 5.0, 5.0], [6, 1, 1], true);
    let model = HeatModel {
        bodies: vec![body("Bar", mesh, steel(50.0))],
        conditions: vec![act(
            "Heater",
            0,
            "x0",
            FaceAction::Flow(Amount::Table(switch)),
        )],
        ..HeatModel::default()
    };
    let h = run(&model, &span(30.0, 293.0));
    near(h.conditions[0], 1000.0 + 500.0, 1e-9);
    near(h.stored, 1500.0, 1e-7);
    // The ends of the switching are met by a step.
    for t in [10.0, 20.0] {
        assert!(h.steps.iter().any(|s| s.time == t));
    }
}

#[test]
fn a_steady_start_stays_and_a_long_time_ends_steady() {
    let mesh = block([0.0; 3], [20.0, 5.0, 5.0], [4, 1, 1], true);
    let model = HeatModel {
        bodies: vec![body("Bar", mesh, steel(50.0))],
        conditions: vec![
            act("Hot", 0, "x0", held(400.0)),
            act("Air", 0, "x1", fluid(0.5, 300.0)),
        ],
        ..HeatModel::default()
    };
    let steady_state = solve(&model);
    let off = |h: &HeatHistory, k: usize| {
        let t = h.temperature[0].values(k);
        let pairs = t.iter().zip(&steady_state.temperature[0]);
        pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
    };
    let mut time = span(200.0, 300.0);
    time.keep = Keep::Even(4);
    let h = run(&model, &time);
    assert_eq!(h.temperature[0].len(), 5);
    assert!(off(&h, 4) < 0.05, "{}", off(&h, 4));
    time.start = Start::Steady;
    let h = run(&model, &time);
    assert!((0..5).all(|k| off(&h, k) < 1e-3));
}

#[test]
fn heat_capacity_with_a_peak_loses_no_heat() {
    // Between 600 and 610 K the material takes up ten times as much.
    let c = Curve::new(vec![
        [599.0, STEEL],
        [600.0, 10.0 * STEEL],
        [610.0, 10.0 * STEEL],
        [611.0, STEEL],
    ])
    .expect("a curve");
    let taken_up = c.integral(500.0, 700.0);
    let mesh = block([0.0; 3], [10.0; 3], [2, 1, 1], true);
    let model = HeatModel {
        bodies: vec![body("Block", mesh, HeatMaterial::new(1e4).with_capacity(c))],
        conditions: vec![act("Heater", 0, "x0", FaceAction::Flow(1e4.into()))],
        ..HeatModel::default()
    };
    let end = 1000.0 * taken_up / 1e4;
    let h = run(&model, &span(end, 500.0));
    let last = &h.steps[h.steps.len() - 1];
    println!(
        "{} steps, {:.2} to {:.2} K",
        h.steps.len(),
        last.lowest,
        last.highest
    );
    near(0.5 * (last.lowest + last.highest), 700.0, 2e-3);
}

#[test]
fn time_needs_a_capacity_and_can_be_stopped() {
    let mesh = block([0.0; 3], [10.0; 3], [1, 1, 1], true);
    let mut model = HeatModel {
        bodies: vec![body("Block", mesh, HeatMaterial::new(50.0))],
        ..HeatModel::default()
    };
    let go = |m: &HeatModel, step: &mut dyn FnMut(&StepSummary) -> bool| {
        over_time(m, &span(1.0, 300.0), &SolveOptions::default(), step).err()
    };
    let no_capacity = HeatError::NoCapacity("Block".into());
    assert_eq!(go(&model, &mut |_| true), Some(no_capacity));
    model.bodies[0].material = steel(50.0);
    assert_eq!(go(&model, &mut |s| s.time <= 0.0), Some(HeatError::Stopped));
    assert_eq!(go(&model, &mut |_| true), None);
}
