// SPDX-License-Identifier: AGPL-3.0-or-later
//! The turbulent layer on a flat plate, five million Reynolds numbers a metre, at a
//! fifth of the speed of sound.
//!
//! The reference is what the same model of turbulence gives elsewhere: the page of
//! the Turbulence Model Benchmarking Working Group (first of NASA Langley) lists a
//! friction number of 0.002683 at 0.970 m for a mesh of 273 by 193 lines.

use crate::flow::{HIGH_X, HIGH_Y, LOW_X, LOW_Y};
use crate::gas::{run, steady, K, PLAIN};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{blocks, Gas, GasCase, GasCondition, GasEntering, Place, Turbulence, Wall};

const MACH: f64 = 0.2;
const REYNOLDS: f64 = 5e6;
const PLATE: Place = Place::Wall(1);
const AT: f64 = 0.970;

pub fn problem() -> Problem {
    Problem {
        id: "turbulent-plate",
        title: "Turbulent layer on a flat plate",
        physics: Physics::Flow,
        about: "A plate of 2 m along an even stream of a fifth of the speed of sound.",
        source: Source::Benchmark("Turbulence Model Benchmarking Working Group, flat plate"),
        inputs: vec![
            Input::new("Reynolds number at 1 m", REYNOLDS, ""),
            Input::new("speed over that of sound", MACH, ""),
        ],
        checks: vec![Check::theory(
            "friction number at 0.970 m",
            "",
            0.002_683,
            0.05,
        )],
        status: Status::Solved(Method {
            sizes: &[80.0, 40.0],
            judged_from: 1,
            solve,
        }),
    }
}

/// `size`: along the plate. The first cell ends about two wall units from it.
fn solve(size: f64) -> Result<Run, VerifyError> {
    const BEFORE: f64 = 0.32;
    const GROWTH: f64 = 9.6;
    let long = BEFORE + 2.0;
    let along = (1000.0 * long / size).round() as usize;
    let across = (2560.0 / size).round() as usize;
    let mut mesh = blocks([along, across, 1], [false, false, true], |p| {
        let y = (GROWTH * p.y).exp_m1() / GROWTH.exp_m1();
        DVec3::new(long * p.x - BEFORE, y, 0.1 * p.z)
    });
    for i in 0..mesh.bounds.len() {
        let b = mesh.bounds[i];
        if b.place == LOW_Y && mesh.bound_centre(&b).x > 0.0 {
            mesh.bounds[i].place = PLATE;
        }
    }
    let speed = MACH * K.sqrt();
    let enters = GasEntering {
        temperature: 1.0,
        turbulence: 0.000_39,
        viscosity_ratio: 0.009,
    };
    let stream = GasCondition::Stream(DVec3::X * speed, 1.0, enters);
    let gas = Gas {
        viscosity: speed / REYNOLDS,
        ..PLAIN
    };
    let mut case = GasCase::new(gas)
        .with(LOW_X, stream.clone())
        .with(HIGH_Y, stream)
        .with(HIGH_X, GasCondition::Pressure(1.0, enters))
        .with(PLATE, GasCondition::Wall(Wall::default()));
    case.turbulence = Turbulence::Sst;
    let flow = steady(&mesh, &case, 1e-5, None)?;
    let near = (flow.walls.iter())
        .filter(|w| w.place == PLATE)
        .min_by(|a, b| (a.centre.x - AT).abs().total_cmp(&(b.centre.x - AT).abs()))
        .ok_or(VerifyError::NothingToMeasure("the plate"))?;
    Ok(run(&mesh, vec![near.shear.x / (0.5 * speed * speed)]))
}
