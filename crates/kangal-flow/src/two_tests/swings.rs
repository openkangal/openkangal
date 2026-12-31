// SPDX-License-Identifier: AGPL-3.0-or-later
//! Waves in a tank.

use super::*;
use crate::two::Moved;
use std::f64::consts::PI;
use std::sync::Arc;

/// The time of the slowest wave in a tank, linear theory.
fn own_time(long: f64, deep: f64) -> f64 {
    let k = PI / long;
    2.0 * PI / (G * k * (k * deep).tanh()).sqrt()
}

/// Where a curve crosses zero, by the time.
fn crossings(points: &[(f64, f64)]) -> Vec<f64> {
    (points.windows(2))
        .filter(|w| w[0].1 * w[1].1 < 0.0)
        .map(|w| w[0].0 - w[0].1 * (w[1].0 - w[0].0) / (w[1].1 - w[0].1))
        .collect()
}

#[test]
fn water_swings_in_a_tank_at_its_own_time() {
    let (long, deep) = (0.5, 0.25);
    let mesh = box_of([40, 1, 32], DVec3::new(long, 0.0125, 0.4));
    let mut case = water(vec![Filled::Below {
        through: DVec3::new(0.5 * long, 0.0, deep),
        up: DVec3::new(0.04, 0.0, 1.0),
    }]);
    case.liquid.viscosity = 0.0;
    case.gas.viscosity = 0.0;
    let own = own_time(long, deep);
    let runs = Runs {
        time: 4.2 * own,
        samples: 420,
        ..Runs::default()
    };
    let out = run(&mesh, &case, runs);
    let curve: Vec<(f64, f64)> = (out.samples.iter())
        .map(|s| (s.time, s.middle.x - 0.5 * long))
        .collect();
    let zeros = crossings(&curve);
    let period = 2.0 * (zeros[7] - zeros[0]) / 7.0;
    let swing = |from: f64, to: f64| {
        let own = curve
            .iter()
            .filter(|p| p.0 >= from * own && p.0 <= to * own);
        own.map(|p| p.1.abs()).fold(0.0, kangal_field::larger)
    };
    println!(
        "period {period} of {own}; swing {} then {}, {} steps",
        swing(0.0, 0.3),
        swing(3.7, 4.2),
        out.steps
    );
    assert!((period / own - 1.0).abs() < 0.01, "{period} {own}");
    let kept = swing(3.7, 4.2) / swing(0.0, 0.3);
    assert!((0.85..1.02).contains(&kept), "{kept}");
}

/// A tank that is pushed along: the surface leans back by the push over the weight, once it
/// has come to rest, and the walls bear the push.
#[test]
fn a_pushed_tank_leans_its_water_back() {
    let (long, deep) = (0.2, 0.08);
    let mesh = box_of([20, 1, 16], DVec3::new(long, 0.01, 0.16));
    let mut case = water(vec![below(deep)]);
    // Thick, so that it comes to rest soon.
    case.liquid.viscosity = 5.0;
    case.sticks = false;
    let push = 0.2 * G;
    case.pulls.moved = Some(Moved(Arc::new(move |t: f64| {
        DVec3::X * push * (t / 0.5).min(1.0)
    })));
    let runs = Runs {
        time: 3.0,
        ..Runs::default()
    };
    let out = run(&mesh, &case, runs);
    let last = out.samples.last().unwrap();
    // The middle of a leaning layer: tan · L² / (12 h) to the side.
    let shift = 0.5 * long - last.middle.x;
    let told = 0.2 * long * long / (12.0 * deep);
    assert!((shift / told - 1.0).abs() < 0.02, "{shift} {told}");
    let along: f64 = last.pushes.iter().map(|p| p.force.x).sum();
    let mass = last.liquid * 998.2 + (0.2 * 0.01 * 0.16 - last.liquid) * 1.204;
    assert!((along / (-mass * push) - 1.0).abs() < 0.01, "{along}");
}
