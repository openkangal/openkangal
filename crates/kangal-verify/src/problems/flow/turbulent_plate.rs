// SPDX-License-Identifier: AGPL-3.0-or-later
//! The turbulent layer on a flat plate in a liquid, five million Reynolds numbers a metre, by
//! the usual equations and by the quick one, with cells down to the film and with cells the
//! law of the wall fills.
//!
//! The references are what the same equations give elsewhere: the turbulence modeling resource
//! lists friction numbers at 0.970 m of 0.002683 for the usual ones and 0.0027056 for the
//! quick one, and 0.0028456 for the drag of the whole plate of 2 m.

use crate::flow::{fluid, outlet, reynolds, run, steady};
use crate::{Check, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{
    blocks, Case, Condition, Entering, Flat, Mesh, Place, Turbulence, Velocity, Wall,
};

const REYNOLDS: f64 = 5e6;
const PLATE: Place = Place::Wall(1);
const AT: f64 = 0.970;

pub fn problem() -> Problem {
    let at = "friction number at 0.970 m";
    Problem {
        id: "turbulent-plate-liquid",
        title: "Turbulent layer on a flat plate, by two sets of equations",
        physics: Physics::Flow,
        about: "A plate of 2 m along an even stream of 1 m/s. The first cells lie at one wall unit, and in the last check at forty.",
        source: Source::Benchmark("Turbulence Model Benchmarking Working Group, flat plate"),
        inputs: vec![reynolds(REYNOLDS)],
        checks: vec![
            Check::theory(at, "", 0.002_683, 0.02),
            Check::theory("drag number of the plate", "", 0.002_845_57, 0.02),
            Check::theory("the same at 0.970 m by the quick equation", "", 0.002_705_6, 0.02),
            Check::theory("the same with cells of forty wall units", "", 0.002_683, 0.05),
        ],
        status: Status::Solved(Method {
            sizes: &[80.0, 40.0],
            judged_from: 1,
            solve,
        }),
    }
}

/// `size`: along the plate; `first`: how high the first cells are, m. The columns of cells
/// follow each other, so that each is solved at once.
fn made(size: f64, first: f64, growth: f64) -> Mesh {
    const BEFORE: f64 = 0.32;
    let long = BEFORE + 2.0;
    let along = (1000.0 * long / size).round() as usize;
    let mut at = vec![0.0];
    let mut high = first;
    while at[at.len() - 1] < 1.0 {
        at.push(at[at.len() - 1] + high);
        high = (high * growth).min(0.1);
    }
    let rows = at.len() - 1;
    let mut mesh = blocks([rows, along, 1], [false, false, true], |p| {
        let y = at[(p.x * rows as f64).round() as usize];
        DVec3::new(long * (1.0 - p.y) - BEFORE, y, 0.1 * p.z)
    });
    let column = |k: usize| [(k * rows) as u32, ((k + 1) * rows) as u32];
    mesh.flat = Flat {
        first: 0,
        across: (0..along * rows)
            .map(|c| DVec3::Y * (at[c % rows + 1] - at[c % rows]))
            .collect(),
        columns: (0..along).map(column).collect(),
    };
    for i in 0..mesh.bounds.len() {
        let b = mesh.bounds[i];
        if b.place == Place::Side(0) && mesh.bound_centre(&b).x > 0.0 {
            mesh.bounds[i].place = PLATE;
        }
    }
    mesh
}

/// The friction number at one place, and of the whole plate.
fn friction(mesh: &Mesh, turbulence: Turbulence) -> Result<[f64; 2], VerifyError> {
    let enters = Entering {
        turbulence: (0.75 / REYNOLDS).sqrt(),
        viscosity_ratio: 0.009,
        ..Entering::default()
    };
    let stream = Condition::Velocity(Velocity::Vector(DVec3::X), enters);
    let mut case = Case::new(fluid(1.0 / REYNOLDS, 1.0))
        .with(Place::Side(3), stream)
        .with(Place::Side(2), outlet())
        .with(Place::Side(1), outlet())
        .with(PLATE, Condition::Wall(Wall::default()));
    case.turbulence = turbulence;
    let flow = steady(mesh, &case)?;
    let on = || flow.walls.iter().filter(|w| w.place == PLATE);
    let near = on()
        .min_by(|a, b| (a.centre.x - AT).abs().total_cmp(&(b.centre.x - AT).abs()))
        .ok_or(VerifyError::NothingToMeasure("the plate"))?;
    let area: f64 = on().map(|w| w.area.length()).sum();
    let pull: f64 = on().map(|w| w.shear.x * w.area.length()).sum();
    Ok([2.0 * near.shear.x, 2.0 * pull / area])
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    // The friction velocity at the place that is looked at.
    let star = (0.5f64 * 0.002_683).sqrt();
    let unit = 1.0 / (REYNOLDS * star);
    let growth = 1.0 + 0.2 * (size / 40.0).min(1.5);
    let fine = made(size, 2.0 * unit, growth);
    let [here, whole] = friction(&fine, Turbulence::Sst)?;
    let [quick, _] = friction(&fine, Turbulence::Quick)?;
    let [coarse, _] = friction(&made(size, 80.0 * unit, growth), Turbulence::Sst)?;
    Ok(run(&fine, vec![here, whole, quick, coarse]))
}
