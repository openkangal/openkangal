// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reactions, moments, energy and reciprocity.
//!
//! Whatever the mesh, a solution must satisfy to rounding:
//!
//! * the support forces cancel the loads, in force and in moment;
//! * the reaction to a pressure on a flat face is pressure times area;
//! * half the work of the loads is the strain energy (Clapeyron), integrated
//!   here from the displacements apart from the solver;
//! * the work of one load on the displacements of another is that of the
//!   other on its own (Betti).
//!
//! The part is an angle bracket of flat faces, so its elements are straight
//! and the energy is integrated exactly.

use super::with_steel;
use crate::engine::{mesh, set, solve as solve_fe, vectors, POISSON, YOUNG};
use crate::geometry::{polygon, Part};
use crate::sample::moment;
use crate::strain_energy::strain_energy;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_fe::Material;

const BASE: f64 = 60.0;
const HEIGHT: f64 = 48.0;
const WALL: f64 = 8.0;
const WIDTH: f64 = 30.0;
const PRESSURE: f64 = 1.0;
const FORCE: DVec3 = DVec3::new(0.0, -500.0, 200.0);

const ROUNDING: f64 = 1e-8;

pub fn problem() -> Problem {
    Problem {
        id: "balance",
        title: "Balance of forces, moments and energy",
        physics: Physics::Static,
        about: "An angle bracket clamped at the end of its base; a pressure on the outside of the wall, and a second case with a force on its top.",
        source: Source::ClosedForm("equilibrium, Clapeyron's and Betti's theorems"),
        inputs: with_steel(vec![
            Input::new("base", BASE, "mm"),
            Input::new("height", HEIGHT, "mm"),
            Input::new("wall and base thickness", WALL, "mm"),
            Input::new("width", WIDTH, "mm"),
            Input::new("pressure", PRESSURE, "MPa"),
            Input::new("force along y", FORCE.y, "N"),
            Input::new("force along z", FORCE.z, "N"),
        ]),
        checks: vec![
            Check::exact("reaction to the pressure", "N", -PRESSURE * HEIGHT * WIDTH, ROUNDING),
            Check::zero("force left over, over the load", ROUNDING),
            Check::zero("moment left over, over that of the load", ROUNDING),
            Check::zero("work less strain energy, over the work", ROUNDING),
            Check::zero("difference of the two mutual works, over one", ROUNDING),
        ],
        status: Status::Solved(Method {
            sizes: &[8.0, 5.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let profile = polygon(&[
        [0.0, 0.0],
        [BASE, 0.0],
        [BASE, WALL],
        [WALL, WALL],
        [WALL, HEIGHT],
        [0.0, HEIGHT],
    ]);
    let part = Part::extruded(&profile, WIDTH)?;
    let mesh = mesh(&part, size)?;
    let mut held = kangal_fe::Problem::new(Material {
        e: YOUNG,
        nu: POISSON,
    });
    held.restrain_set(&mesh, &set(part.side(1)?), [true; 3], 0.0)?;
    let mut pushed = held.clone();
    pushed.pressure_on_side_set(&mesh, &set(part.side(5)?), PRESSURE)?;
    let mut pulled = held;
    pulled.force_on_side_set(&mesh, &set(part.side(4)?), FORCE.to_array())?;

    let load = vectors(&kangal_fe::load_vector(&mesh, &pushed)?);
    let other_load = vectors(&kangal_fe::load_vector(&mesh, &pulled)?);
    let (f, reaction) = solve_fe(&mesh, &pushed)?;
    let (other, _) = solve_fe(&mesh, &pulled)?;

    let sum = |v: &[DVec3]| v.iter().sum::<DVec3>();
    let work = |f: &[DVec3], u: &[DVec3]| f.iter().zip(u).map(|(f, u)| f.dot(*u)).sum::<f64>();
    let turning = moment(&f.nodes, &load);
    let own = 0.5 * work(&load, &f.displacement);
    let stored = strain_energy(&mesh, &f.displacement, YOUNG, POISSON)?;
    let mutual = work(&load, &other.displacement);
    let returned = work(&other_load, &f.displacement);
    Ok(f.run(vec![
        sum(&reaction).x,
        (sum(&load) + sum(&reaction)).length() / sum(&load).length(),
        (turning + moment(&f.nodes, &reaction)).length() / turning.length(),
        (own - stored).abs() / own.abs(),
        (mutual - returned).abs() / mutual.abs(),
    ]))
}
