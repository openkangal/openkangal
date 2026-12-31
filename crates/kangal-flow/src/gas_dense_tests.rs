// SPDX-License-Identifier: AGPL-3.0-or-later
//! A gas under pressure in simple rooms, waves at open ends, and steps that do not settle.

use super::*;
use crate::{blocks, Place, Start, Time};
use glam::DVec3;
use kangal_burn::{Cubic, CARBON_DIOXIDE};

const PLAIN: Gas = Gas {
    gas_constant: 1.0,
    heat_capacity: 3.5,
    warms: None,
    dense: None,
    viscosity: 0.0,
    prandtl: 0.72,
    warming: None,
};

fn carbon() -> Gas {
    let [t, p, w, r] = CARBON_DIOXIDE;
    Gas {
        gas_constant: r,
        heat_capacity: 850.0,
        dense: Cubic::new(r, t, p, w),
        ..PLAIN
    }
}

/// Dense gas streams through cells it could change in, and nothing changes.
#[test]
fn a_dense_stream_stays_as_it_is() {
    let mesh = blocks([5, 4, 3], [false; 3], |p| p);
    let speed = DVec3::new(60.0, 20.0, -10.0);
    let stream = GasCondition::Stream(speed, 6e6, GasEntering::at(330.0));
    let case = (0..6).fold(GasCase::new(carbon()), |c, s| {
        c.with(Place::Side(s), stream.clone())
    });
    let options = Options {
        rounds: 5,
        ..Options::default()
    };
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let flow = solve_gas(&mesh, &case, &options, &mut watch).unwrap();
    let density = carbon().density_at(6e6, 330.0);
    for (i, u) in flow.velocity.iter().enumerate() {
        assert!((*u - speed).length() < 1e-7, "{u}");
        assert!((flow.pressure[i] / 6e6 - 1.0).abs() < 1e-9);
        assert!((flow.density[i] / density - 1.0).abs() < 1e-9);
    }
}

fn as_it_is(f: GasFlow) -> Flow {
    Flow {
        velocity: f.velocity,
        pressure: f.pressure,
        temperature: f.temperature,
        rounds: f.rounds,
        converged: f.converged,
        ..Flow::default()
    }
}

/// A tube of 200 cells with a wave of a hundredth of the pressure that runs to the right, and
/// what is left of it once it has met the end.
fn left_of_a_wave(end: &GasCondition, time: Time, rounds: usize) -> (Marched, f64) {
    let n = 200;
    let mesh = blocks([n, 1, 1], [false; 3], |p| p * DVec3::new(1.0, 0.1, 0.1));
    let more = |i: usize| {
        let x = (i as f64 + 0.5) / n as f64;
        0.01 * (-((x - 0.5) / 0.05).powi(2)).exp()
    };
    let options = Options {
        rounds,
        tolerance: 1e-7,
        time: Some(time),
        start: Some(Start {
            velocity: (0..n).map(|i| DVec3::X * more(i) / 1.4f64.sqrt()).collect(),
            pressure: (0..n).map(|i| 1.0 + more(i)).collect(),
            temperature: (0..n).map(|i| 1.0 + more(i) / 3.5).collect(),
            ..Start::default()
        }),
        ..Options::default()
    };
    let case = GasCase::new(PLAIN)
        .with(Place::Side(0), end.clone())
        .with(Place::Side(1), end.clone());
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let mut times = Vec::new();
    let march = March {
        keep: vec![0.5 * time.step * time.steps as f64],
        means_from: Some(0.0),
        ..March::default()
    };
    let ran = march_gas(
        &mesh,
        &case,
        &options,
        &march,
        &as_it_is,
        &mut watch,
        &mut |at, _| times.push(at),
    )
    .unwrap();
    assert_eq!(times.len(), 1);
    assert!(ran.means.is_some());
    let left = ran.flow.pressure.iter().map(|p| (p - 1.0).abs());
    let left = left.fold(0.0, f64::max) / 0.01;
    (ran, left)
}

#[test]
fn a_quiet_end_lets_a_wave_out() {
    let time = Time {
        step: 0.004,
        steps: 150,
    };
    let enters = GasEntering::at(1.0);
    let (ran, quiet) = left_of_a_wave(&GasCondition::Quiet(1.0, 0.25, enters), time, 20);
    let (_, held) = left_of_a_wave(&GasCondition::Pressure(1.0, enters), time, 20);
    // Of an end that holds its pressure the wave comes back turned over.
    assert!(quiet < 0.06 && held > 0.5, "{quiet} {held}");
    assert!(ran.steps >= 150);
    // Sound runs 0.95 cells in a step.
    assert!((ran.crossed - 0.95).abs() < 0.02, "{}", ran.crossed);
}

/// With three rounds no long step settles: it is halved, and the time stays what it was.
#[test]
fn a_step_that_does_not_settle_is_made_of_shorter_ones() {
    let time = Time {
        step: 0.1,
        steps: 2,
    };
    let end = GasCondition::Pressure(1.0, GasEntering::at(1.0));
    let (ran, _) = left_of_a_wave(&end, time, 3);
    assert!(
        ran.thrown > 0 && ran.steps > 2,
        "{} {}",
        ran.thrown,
        ran.steps
    );
    assert!(ran.shortest < 0.1);
    assert!((ran.flow.rounds.last().unwrap().time - 0.2).abs() < 1e-12);
}
