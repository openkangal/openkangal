// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rod of `cylinder_steady` at Reynolds number 100: eddies leave it in
//! turn above and below.
//!
//! Benchmark 2D-2 of Schäfer and Turek (1996), as the middle of the ranges
//! the participants agreed on: largest drag 3.22 to 3.24, frequency times
//! diameter over speed 0.295 to 0.305.

use super::cylinder_steady::{case, channel, ROD};
use crate::flow::{compute, reynolds, run};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{solve_march, ByError, Flow, March, Mesh, Options, Round, Time, Watch, Watched};

/// s
const STEP: f64 = 0.005;
const END: f64 = 5.0;
/// Of the speed of the flow.
const TOLERANCE: f64 = 3e-4;

pub fn problem() -> Problem {
    Problem {
        id: "cylinder-shedding",
        title: "Eddies behind a rod",
        physics: Physics::Flow,
        about: "The rod of the steady case in a flow of 1 m/s, followed in time until the eddies come and go evenly.",
        source: Source::Benchmark("Schäfer and Turek, 2D-2"),
        inputs: vec![
            Input::new("diameter", 100.0, "mm"),
            reynolds(100.0),
            Input::new("step in time", STEP, "s"),
        ],
        checks: vec![
            Check::theory("largest drag number", "", 3.23, 0.03),
            Check::theory("shedding number", "", 0.300, 0.03),
        ],
        status: Status::Solved(Method {
            sizes: &[5.125, 2.5625],
            judged_from: 0,
            solve,
        }),
    }
}

/// The same with steps as long as their error allows.
pub fn found_steps() -> Problem {
    Problem {
        id: "cylinder-shedding-found-steps",
        title: "Eddies behind a rod, with steps found from their error",
        about: "The rod of the steady case in a flow of 1 m/s; each step in time is as long as an error of 0.0003 allows.",
        inputs: vec![
            Input::new("diameter", 100.0, "mm"),
            reynolds(100.0),
            Input::new("error of a step", TOLERANCE, ""),
        ],
        status: Status::Solved(Method {
            sizes: &[5.125, 2.5625],
            judged_from: 0,
            solve: solve_found,
        }),
        ..problem()
    }
}

fn solve_found(size: f64) -> Result<Run, VerifyError> {
    let (mesh, depth) = channel(size / 1000.0)?;
    let march = March {
        by_error: Some(ByError {
            tolerance: TOLERANCE,
            crossed: 5.0,
        }),
        ..March::default()
    };
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let ran = solve_march(
        &mesh,
        &case(1.5),
        &options(),
        &mut watch,
        &march,
        &mut |_, _| {},
    )?;
    measured(&mesh, depth, &ran.flow)
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let (mesh, depth) = channel(size / 1000.0)?;
    let flow = compute(&mesh, &case(1.5), &options())?;
    measured(&mesh, depth, &flow)
}

fn options() -> Options {
    let on_rod = |along| Watched::Force {
        walls: vec![ROD],
        along,
    };
    Options {
        rounds: 5,
        tolerance: 1e-4,
        time: Some(Time {
            step: STEP,
            steps: (END / STEP) as usize,
        }),
        watched: vec![on_rod(DVec3::X), on_rod(DVec3::Y)],
        ..Options::default()
    }
}

fn measured(mesh: &Mesh, depth: f64, flow: &Flow) -> Result<Run, VerifyError> {
    // The last second: three swings.
    let late = flow.rounds.iter().filter(|r| r.time > END - 1.0);
    let drag = late.map(|r| r.watched[0]).fold(0.0, f64::max) / (0.5 * 0.1 * depth);
    let period = period(&flow.rounds).ok_or(VerifyError::NothingToMeasure("even eddies"))?;
    Ok(run(mesh, vec![drag, 0.1 / period]))
}

/// Time between the last two moments at which the lift turned upwards.
fn period(rounds: &[Round]) -> Option<f64> {
    let mut turns = (rounds.windows(2))
        .filter(|p| p[0].watched[1] < 0.0 && p[1].watched[1] >= 0.0)
        .map(|p| {
            let (a, b) = (p[0].watched[1], p[1].watched[1]);
            p[0].time + (p[1].time - p[0].time) * a / (a - b)
        });
    let last = turns.next_back()?;
    Some(last - turns.next_back()?)
}
