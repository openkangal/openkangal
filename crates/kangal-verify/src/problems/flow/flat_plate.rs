// SPDX-License-Identifier: AGPL-3.0-or-later
//! The layer on a flat plate in an even stream.
//!
//! Blasius: the friction at the distance `x` from the front edge is
//! `0.664 / sqrt(Re_x)` of the pressure of the motion. It leaves out what the
//! layer does to the stream around it, about 1 % at these Reynolds numbers.
//!
//! The stream has to be free: with the inlet 0.5 m before the plate and the
//! upper side 1 m above it, the plate speeds the stream up by 1.4 %, which adds
//! 3 % to the friction at 0.5 m.

use crate::flow::{fluid, outlet, reynolds, run, steady, HIGH_X, HIGH_Y, LOW_X, LOW_Y};
use crate::{Check, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{blocks, Case, Condition, Entering, Mesh, Place, Velocity};

const REYNOLDS: f64 = 1e4;
const PLATE: Place = Place::Wall(1);

pub fn problem() -> Problem {
    let friction = |x: f64| 0.664 / (REYNOLDS * x).sqrt();
    Problem {
        id: "flat-plate",
        title: "Friction on a flat plate",
        physics: Physics::Flow,
        about: "A plate of 1.2 m along a stream of 1 m/s; the friction at two places.",
        source: Source::ClosedForm("Blasius"),
        inputs: vec![reynolds(REYNOLDS)],
        checks: vec![
            Check::theory("friction number at 0.5 m", "", friction(0.5), 0.03),
            Check::theory("friction number at 0.9 m", "", friction(0.9), 0.03),
        ],
        status: Status::Solved(Method {
            sizes: &[42.5, 21.25],
            judged_from: 1,
            solve,
        }),
    }
}

/// The same ten times as fast, with fifteen cells across the layer at its end.
pub fn layered() -> Problem {
    Problem {
        id: "flat-plate-layers",
        title: "Friction on a flat plate with thin layers of cells",
        physics: Physics::Flow,
        about: "A plate of 1.2 m along a stream of 1 m/s with thin cells at it, fifteen of them in the layer that friction slows; the friction 1 m behind the front edge.",
        source: Source::ClosedForm("Blasius"),
        inputs: vec![reynolds(1e5)],
        checks: vec![Check::theory(
            "friction number at 1 m",
            "",
            0.002_100_1,
            0.01,
        )],
        status: Status::Solved(Method {
            sizes: &[42.5, 21.25],
            judged_from: 1,
            solve: solve_layered,
        }),
    }
}

/// Where the lines of cells lie: `count` within `layer`, each 1.1 times as high as the one
/// below, then each 1.25 times as high up to `whole`, m.
fn lines(layer: f64, count: i32, whole: f64) -> Vec<f64> {
    let first = layer * 0.1 / (1.1f64.powi(count) - 1.0);
    let mut out: Vec<f64> = (0..=count)
        .map(|i| first * (1.1f64.powi(i) - 1.0) / 0.1)
        .collect();
    let mut high = first * 1.1f64.powi(count - 1);
    while out[out.len() - 1] < whole {
        high *= 1.25;
        out.push(out[out.len() - 1] + high);
    }
    out
}

fn solve_layered(size: f64) -> Result<Run, VerifyError> {
    const BEFORE: f64 = 3.0;
    // Of the layer at 1 m: 4.91 over the root of the Reynolds number.
    let at = lines(4.91 / 1e5f64.sqrt(), 15, 6.0);
    let long = BEFORE + 1.2;
    let along = (1000.0 * long / size).round() as usize;
    let rows = at.len() - 1;
    let mut mesh = blocks([along, rows, 1], [false, false, true], |p| {
        let y = at[(p.y * rows as f64).round() as usize];
        DVec3::new(long * p.x - BEFORE, y, 0.1 * p.z)
    });
    let plate = on_plate(&mut mesh, 1e5)?;
    Ok(run(&mesh, vec![plate(1.0)]))
}

/// `size`: along the plate. Across it the cells begin 300 times thinner than
/// they end.
fn solve(size: f64) -> Result<Run, VerifyError> {
    const GROWTH: f64 = 5.75;
    /// From the inlet to the plate, and above it, m.
    const BEFORE: f64 = 3.0;
    const ABOVE: f64 = 6.0;
    let long = BEFORE + 1.2;
    let along = (1000.0 * long / size).round() as usize;
    let across = (1700.0 / size).round() as usize;
    let mut mesh = blocks([along, across, 1], [false, false, true], |p| {
        let y = ABOVE * (GROWTH * p.y).exp_m1() / GROWTH.exp_m1();
        DVec3::new(long * p.x - BEFORE, y, 0.1 * p.z)
    });
    let friction = on_plate(&mut mesh, REYNOLDS)?;
    Ok(run(&mesh, vec![friction(0.5), friction(0.9)]))
}

/// The friction number by the distance from the front edge, which lies at x = 0 on the low
/// side of `mesh`.
fn on_plate(mesh: &mut Mesh, re: f64) -> Result<impl Fn(f64) -> f64, VerifyError> {
    for i in 0..mesh.bounds.len() {
        let b = mesh.bounds[i];
        if b.place == LOW_Y && mesh.bound_centre(&b).x > 0.0 {
            mesh.bounds[i].place = PLATE;
        }
    }
    let stream = Condition::Velocity(Velocity::Vector(DVec3::X), Entering::default());
    let case = Case::new(fluid(1.0 / re, 1.0))
        .with(LOW_X, stream)
        .with(HIGH_X, outlet())
        .with(HIGH_Y, outlet());
    let flow = steady(mesh, &case)?;
    let mut plate: Vec<(f64, f64)> = (flow.walls.iter())
        .filter(|w| w.place == PLATE)
        .map(|w| (w.centre.x, 2.0 * w.shear.x))
        .collect();
    plate.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(move |x: f64| {
        let i = plate.partition_point(|p| p.0 < x).clamp(1, plate.len() - 1);
        let (a, b) = (plate[i - 1], plate[i]);
        a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)
    })
}
