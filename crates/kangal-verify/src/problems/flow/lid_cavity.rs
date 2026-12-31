// SPDX-License-Identifier: AGPL-3.0-or-later
//! The square room whose lid slides, at Reynolds number 1000.
//!
//! The extremes of the velocity on the two centre lines are those of Botella
//! and Peyret (*Computers & Fluids* 27, 1998), computed with a spectral
//! method: `u = -0.3885698`, `v = 0.3769447` and `-0.5270771`. Ghia, Ghia and
//! Shin (1982) give the same within 2 % on their mesh of 129 lines.

use crate::flow::{boxed, fluid, reynolds, run, steady, still, HIGH_X, HIGH_Y, LOW_X, LOW_Y};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{Case, Condition, Fineness, Flow, Mesh, Motion, NoWalls, Wall};

pub fn problem() -> Problem {
    let check = |name, value| Check::exact(name, "m/s", value, 0.03);
    Problem {
        id: "lid-cavity",
        title: "Square room with a sliding lid",
        physics: Physics::Flow,
        about: "Fluid in a square room of 1 m, driven by its lid that slides with 1 m/s.",
        source: Source::Benchmark("Botella and Peyret 1998"),
        inputs: vec![Input::new("side", 1000.0, "mm"), reynolds(1000.0)],
        checks: vec![
            check("least u on the upright centre line", -0.388_569_8),
            check("largest v on the level centre line", 0.376_944_7),
            check("least v on the level centre line", -0.527_077_1),
        ],
        status: Status::Solved(Method {
            sizes: &[62.5, 31.25, 15.625],
            judged_from: 2,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let h = size / 1000.0;
    let fine = Fineness::even(h);
    let far = DVec3::new(1.0, 1.0, h);
    let mesh = boxed(&NoWalls, (DVec3::ZERO, far), [false, false, true], &fine)?;
    let lid = Wall {
        motion: Motion::Sliding(DVec3::X),
        ..Wall::default()
    };
    let case = Case::new(fluid(1e-3, 1.0))
        .with(LOW_X, still())
        .with(HIGH_X, still())
        .with(LOW_Y, still())
        .with(HIGH_Y, Condition::Wall(lid));
    let flow = steady(&mesh, &case)?;
    let u = on_centre_line(&mesh, &flow, 0, h);
    let v = on_centre_line(&mesh, &flow, 1, h);
    Ok(run(
        &mesh,
        vec![-peak(&u, -1.0), peak(&v, 1.0), -peak(&v, -1.0)],
    ))
}

/// The velocity along `axis` on the line through the middle square to it,
/// between the two rows of cells beside the line.
fn on_centre_line(mesh: &Mesh, flow: &Flow, axis: usize, h: f64) -> Vec<f64> {
    let along = 1 - axis;
    let mut out = vec![0.0; (1.0 / h).round() as usize];
    for (c, u) in mesh.centre.iter().zip(&flow.velocity) {
        if (c[axis] - 0.5).abs() < 0.75 * h {
            out[(c[along] / h) as usize] += 0.5 * u[axis];
        }
    }
    out
}

/// The largest value times `sign`, on a parabola through the largest cell and
/// its neighbours.
fn peak(values: &[f64], sign: f64) -> f64 {
    let v = |i: usize| values[i] * sign;
    let i = (1..values.len() - 1)
        .max_by(|a, b| v(*a).total_cmp(&v(*b)))
        .unwrap_or(1);
    let (a, b, c) = (v(i - 1), v(i), v(i + 1));
    let bend = a - 2.0 * b + c;
    if bend == 0.0 {
        b
    } else {
        b - (c - a).powi(2) / (8.0 * bend)
    }
}
