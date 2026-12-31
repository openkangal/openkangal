// SPDX-License-Identifier: AGPL-3.0-or-later
//! The only calls of the flow solver. Its problems are stated in m, kg and s
//! with a density of one, so that the viscosity is one over the Reynolds
//! number; only the size of the cells is given in mm as elsewhere.

use crate::{Input, Run, VerifyError};
use glam::DVec3;
use kangal_flow::{
    build, solve, Case, Condition, Entering, Fineness, Flow, Fluid, Mesh, Options, Place, Room,
    Velocity, Wall, WallHeat, Walls, Watch,
};
use std::sync::Arc;

/// A fluid with this viscosity and Prandtl number, density and heat capacity
/// one.
pub(crate) fn fluid(viscosity: f64, prandtl: f64) -> Fluid {
    Fluid {
        density: 1.0,
        viscosity,
        conductivity: viscosity / prandtl,
        heat_capacity: 1.0,
        expansion: 1.0,
    }
}

pub(crate) fn still() -> Condition {
    Condition::Wall(Wall::default())
}

pub(crate) fn warm(temperature: f64) -> Condition {
    Condition::Wall(Wall {
        heat: WallHeat::Temperature(temperature),
        ..Wall::default()
    })
}

/// A velocity by the place, with the temperature zero.
pub(crate) fn profile(of: impl Fn(DVec3) -> DVec3 + Send + Sync + 'static) -> Condition {
    Condition::Velocity(
        Velocity::Field(Arc::new(of)),
        Entering {
            temperature: 0.0,
            ..Entering::default()
        },
    )
}

pub(crate) fn outlet() -> Condition {
    Condition::Pressure(0.0, Entering::default())
}

/// A box that may repeat along x, y, z, with walls in it.
pub(crate) fn boxed(
    walls: &dyn Walls,
    (low, high): (DVec3, DVec3),
    repeats: [bool; 3],
    fine: &Fineness,
) -> Result<Mesh, VerifyError> {
    let room = Room::Box {
        low,
        high,
        openings: Vec::new(),
        repeats,
    };
    Ok(build(walls, &room, fine, &|| false)?.mesh)
}

/// The steady flow; one that does not settle is a failure.
pub(crate) fn steady(mesh: &Mesh, case: &Case) -> Result<Flow, VerifyError> {
    steady_to(Options::default().tolerance, mesh, case)
}

/// The same with residuals below `tolerance`, where the mesh alone gives errors as
/// small as those the rounds leave.
pub(crate) fn steady_to(tolerance: f64, mesh: &Mesh, case: &Case) -> Result<Flow, VerifyError> {
    let options = Options {
        rounds: 4000,
        tolerance,
        ..Options::default()
    };
    let flow = compute(mesh, case, &options)?;
    if flow.converged {
        Ok(flow)
    } else {
        Err(VerifyError::NothingToMeasure("a steady flow"))
    }
}

pub(crate) fn compute(mesh: &Mesh, case: &Case, options: &Options) -> Result<Flow, VerifyError> {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    Ok(solve(mesh, case, options, &mut watch)?)
}

pub(crate) fn run(mesh: &Mesh, values: Vec<f64>) -> Run {
    Run {
        elements: mesh.cells(),
        nodes: 0,
        values,
    }
}

/// Mean over the volume of the velocity along x.
pub(crate) fn mean_speed(mesh: &Mesh, flow: &Flow) -> f64 {
    let sum: f64 = (flow.velocity.iter().zip(&mesh.volume))
        .map(|(u, v)| u.x * v)
        .sum();
    sum / mesh.volume.iter().sum::<f64>()
}

pub(crate) fn reynolds(value: f64) -> Input {
    Input::new("Reynolds number", value, "")
}

pub(crate) const LOW_X: Place = Place::Side(0);
pub(crate) const HIGH_X: Place = Place::Side(1);
pub(crate) const LOW_Y: Place = Place::Side(2);
pub(crate) const HIGH_Y: Place = Place::Side(3);
pub(crate) const HIGH_Z: Place = Place::Side(5);
