// SPDX-License-Identifier: AGPL-3.0-or-later
//! Eddies in a box that repeats to all sides, which tear each other into smaller ones and die
//! away: `u = (sin x cos y cos z, -cos x sin y cos z, 0)` at the start, Reynolds number 100.
//!
//! All of them are resolved, so it tells what the way to carry the flow and the steps eat, and
//! nothing of the formula for small eddies. The energy is that of a series of 48 waves in each
//! direction, which 32 waves change by 0.4 % at most.

use crate::flow::{fluid, reynolds, run};
use crate::{Check, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{blocks, solve_march, Case, Flow, March, Mesh, Options, Start, Time, Watch};
use std::f64::consts::TAU;

/// s; the energy is read at the middle and at the end.
const END: f64 = 4.0;
/// Of a cell that the fastest fluid crosses in a step, at most.
const CROSSED: f64 = 0.3;

pub fn problem() -> Problem {
    Problem {
        id: "eddies-that-decay",
        title: "Eddies that die away",
        physics: Physics::Flow,
        about: "Eddies in a box of 2 pi m a side that repeats, carried by the plain half of the cells with a twentieth from upstream; the energy of their motion at 2 and 4 s, 0.125 m²/s² at the start.",
        source: Source::ClosedForm("a series of 48 waves in each direction, computed apart"),
        inputs: vec![reynolds(100.0)],
        checks: vec![
            Check::theory("energy at 2 s", "m²/s²", 0.109_048, 0.03),
            Check::theory("energy at 4 s", "m²/s²", 0.086_819, 0.05),
        ],
        status: Status::Solved(Method {
            // 24, 32 and 64 cells a side.
            sizes: &[261.8, 196.35, 98.17],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let rows = (1000.0 * TAU / size).round() as usize;
    let mesh = blocks([rows; 3], [true; 3], |p| p * TAU);
    let start = Start {
        velocity: (mesh.centre.iter())
            .map(|c| {
                let (x, y) = (c.x.sin() * c.y.cos(), c.x.cos() * c.y.sin());
                DVec3::new(x, -y, 0.0) * c.z.cos()
            })
            .collect(),
        pressure: (mesh.centre.iter())
            .map(|c| ((2.0 * c.x).cos() + (2.0 * c.y).cos()) * ((2.0 * c.z).cos() + 2.0) / 16.0)
            .collect(),
        ..Start::default()
    };
    let steps = 2 * (0.5 * END * rows as f64 / (TAU * CROSSED)).ceil() as usize;
    let options = Options {
        rounds: 20,
        tolerance: 1e-6,
        time: Some(Time {
            step: END / steps as f64,
            steps,
        }),
        upstream: Some(0.05),
        start: Some(start),
        ..Options::default()
    };
    let march = March {
        keep: vec![0.5 * END, END],
        ..March::default()
    };
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let mut found = Vec::new();
    let mut keep = |_: f64, flow: Flow| found.push(energy(&mesh, &flow));
    let case = Case::new(fluid(0.01, 1.0));
    solve_march(&mesh, &case, &options, &mut watch, &march, &mut keep)?;
    Ok(run(&mesh, found))
}

fn energy(mesh: &Mesh, flow: &Flow) -> f64 {
    let all = flow.velocity.iter().zip(&mesh.volume);
    let sum: f64 = all.map(|(u, v)| 0.5 * u.length_squared() * v).sum();
    sum / mesh.volume.iter().sum::<f64>()
}
