// SPDX-License-Identifier: AGPL-3.0-or-later
//! A tube with gas of high pressure on one side and low on the other, 0.2 s after
//! the wall between them is gone (Sod, *J. Comput. Phys.* 27, 1978). A shock runs
//! ahead, then the front between the two gases, and a wave runs back. The pressure
//! between the waves is that at which both sides reach the same speed.

use crate::gas::{along_x, compute, crossing, run, K, PLAIN};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{blocks, GasCase, Options, Start, Time};

/// Pressure and density on both sides, at rest.
const HIGH: (f64, f64) = (1.0, 1.0);
const LOW: (f64, f64) = (0.1, 0.125);
const AFTER: f64 = 0.2;

/// Speed and pressure between the waves.
fn between() -> (f64, f64) {
    let sound = |(p, d): (f64, f64)| (K * p / d).sqrt();
    // What the wave gives to the gas that expands, and the shock to the other.
    let expands =
        |p: f64| 2.0 * sound(HIGH) / (K - 1.0) * (1.0 - (p / HIGH.0).powf(0.5 * (K - 1.0) / K));
    let pushed = |p: f64| {
        let over = LOW.1 * (0.5 * (K + 1.0) * p + 0.5 * (K - 1.0) * LOW.0);
        (p - LOW.0) / over.sqrt()
    };
    let (mut low, mut high) = (LOW.0, HIGH.0);
    for _ in 0..100 {
        let middle = 0.5 * (low + high);
        if pushed(middle) < expands(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    (pushed(low), low)
}

pub fn problem() -> Problem {
    let (speed, pressure) = between();
    let rise = pressure / LOW.0;
    let wide = (K + 1.0) / (K - 1.0);
    let pushed = LOW.1 * (1.0 + wide * rise) / (wide + rise);
    let front = 0.5 + AFTER * speed / (1.0 - LOW.1 / pushed);
    Problem {
        id: "shock-tube",
        title: "Shock tube",
        physics: Physics::Flow,
        about: "Gas of ten times the pressure runs into gas at rest; 0.2 s later.",
        source: Source::ClosedForm("Riemann's problem, values of Sod 1978"),
        inputs: vec![Input::new("length", 1000.0, "mm")],
        checks: vec![
            Check::exact("speed between the waves", "m/s", speed, 0.01),
            Check::exact("pressure between the waves", "Pa", pressure, 0.01),
            Check::exact("density behind the shock", "kg/m³", pushed, 0.01),
            Check::exact("place of the shock", "m", front, 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[10.0, 5.0, 2.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let n = (1000.0 / size).round() as usize;
    let mesh = blocks([n, 1, 1], [false; 3], |p| p * DVec3::new(1.0, 0.1, 0.1));
    let side = |i: usize| if i < n / 2 { HIGH } else { LOW };
    let steps = 2 * n / 4;
    let options = Options {
        rounds: 40,
        tolerance: 1e-6,
        time: Some(Time {
            step: AFTER / steps as f64,
            steps,
        }),
        start: Some(Start {
            velocity: vec![DVec3::ZERO; n],
            pressure: (0..n).map(|i| side(i).0).collect(),
            temperature: (0..n).map(|i| side(i).0 / side(i).1).collect(),
            ..Start::default()
        }),
        ..Options::default()
    };
    let flow = compute(&mesh, &GasCase::new(PLAIN), &options)?;
    if !flow.converged {
        return Err(VerifyError::NothingToMeasure("steps that settle"));
    }
    let at = |x: f64| (x * n as f64) as usize;
    let front = crossing(&along_x(&mesh, &flow.pressure), 0.5 * (between().1 + LOW.0))?;
    Ok(run(
        &mesh,
        vec![
            flow.velocity[at(0.6)].x,
            flow.pressure[at(0.6)],
            flow.density[at(0.78)],
            front,
        ],
    ))
}
