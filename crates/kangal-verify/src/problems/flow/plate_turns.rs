// SPDX-License-Identifier: AGPL-3.0-or-later
//! A smooth plate in a stirred stream, whose layer turns turbulent on its way.
//!
//! The numbers are those of the same equations for a thin layer, marched along the plate by a
//! computation of its own on 145 cells, solved to the wall: the plate known as T3A, whose stream
//! arrives stirred by 3.35 %. It leaves out the front edge and what the layer does to the
//! stream, so the place is allowed 15 %. Friction of a turbulent layer from the edge on would
//! make 7 % more drag.

use crate::flow::{compute, fluid, outlet, reynolds, run, HIGH_X, HIGH_Y, LOW_X, LOW_Y};
use crate::{Check, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{
    blocks, Case, Condition, Entering, Flat, Onset, Options, Place, Turbulence, Velocity, WallValue,
};

/// For each metre.
const REYNOLDS: f64 = 2e5;
const PLATE: Place = Place::Wall(1);
/// From where the stream enters to the plate, and the plate, m.
const BEFORE: f64 = 0.25;
const LONG: f64 = 5.4;
const HIGH: f64 = 1.5;

pub fn by_stream() -> Problem {
    problem(
        "plate-turns-by-stream",
        "A layer that turns turbulent, by what the stream brings",
        [1.167e5, 0.004_15, 0.003_978],
        |size| solve(size, Onset::ByStream),
    )
}

pub fn in_place() -> Problem {
    problem(
        "plate-turns-in-place",
        "A layer that turns turbulent, by one equation",
        [1.315e5, 0.004_14, 0.003_976],
        |size| solve(size, Onset::InPlace),
    )
}

fn problem(
    id: &'static str,
    title: &'static str,
    [begins, friction, drag]: [f64; 3],
    solve: fn(f64) -> Result<Run, VerifyError>,
) -> Problem {
    Problem {
        id,
        title,
        physics: Physics::Flow,
        about: "A smooth plate along a stream stirred by 3.35 % at its front edge, with cells down into the film; where friction begins to rise, the friction behind it, and the drag of the plate.",
        source: Source::ClosedForm("The equations of the layer, marched along the plate"),
        inputs: vec![reynolds(REYNOLDS)],
        checks: vec![
            Check::theory("Reynolds number where friction rises", "", begins, 0.15),
            Check::theory("friction number at 500 000", "", friction, 0.03),
            Check::theory("drag number up to 1 000 000", "", drag, 0.03),
        ],
        status: Status::Solved(Method {
            sizes: &[17.0, 8.5],
            judged_from: 1,
            solve,
        }),
    }
}

/// The heights of the lines of cells: the first at y+ 0.5, each cell 1.12 times as high as the
/// one below.
fn lines() -> Vec<f64> {
    let mut out = vec![0.0];
    let (mut at, mut high) = (0.0, 1e-4);
    while at < HIGH {
        at += high;
        high *= 1.12;
        out.push(at);
    }
    out
}

fn solve(size: f64, onset: Onset) -> Result<Run, VerifyError> {
    let at = lines();
    let rows = at.len() - 1;
    let long = BEFORE + LONG;
    let along = (1000.0 * long / size).round() as usize;
    // The cells of a column stand one after the other.
    let mut mesh = blocks([rows, along, 1], [false, false, true], |p| {
        let y = at[(p.x * rows as f64).round() as usize];
        DVec3::new(long * p.y - BEFORE, y, 0.1 * (1.0 - p.z))
    });
    mesh.flat = Flat {
        first: 0,
        across: (0..along)
            .flat_map(|_| (0..rows).map(|i| DVec3::Y * (at[i + 1] - at[i])))
            .collect(),
        columns: (0..along)
            .map(|c| [(c * rows) as u32, ((c + 1) * rows) as u32])
            .collect(),
    };
    // The low side of the rows is the plate; the lower sides of the columns are inlet and
    // outlet.
    for i in 0..mesh.bounds.len() {
        let b = mesh.bounds[i];
        mesh.bounds[i].place = match b.place {
            LOW_X if mesh.bound_centre(&b).x > 0.0 => PLATE,
            LOW_X => LOW_Y,
            HIGH_X => HIGH_Y,
            LOW_Y => LOW_X,
            HIGH_Y => HIGH_X,
            other => other,
        };
    }
    let enters = Entering {
        turbulence: 0.058_55,
        viscosity_ratio: 11.9,
        ..Entering::default()
    };
    let stream = Condition::Velocity(Velocity::Vector(DVec3::X), enters);
    let mut case = Case::new(fluid(1.0 / REYNOLDS, 1.0))
        .with(LOW_X, stream)
        .with(HIGH_X, outlet())
        .with(HIGH_Y, outlet());
    case.turbulence = Turbulence::Sst;
    case.corrections.onset = onset;
    let options = Options {
        rounds: 12_000,
        ..Options::default()
    };
    let flow = compute(&mesh, &case, &options)?;
    if !flow.converged {
        return Err(VerifyError::NothingToMeasure("a steady flow"));
    }
    let mut plate: Vec<&WallValue> = flow.walls.iter().filter(|w| w.place == PLATE).collect();
    plate.sort_by(|a, b| a.centre.x.total_cmp(&b.centre.x));
    let friction = |w: &WallValue| 2.0 * w.shear.x;
    // Behind the front edge itself, where friction only falls.
    let calm = plate.iter().filter(|w| w.centre.x * REYNOLDS < 4e5);
    let least = calm.min_by(|a, b| friction(a).total_cmp(&friction(b)));
    let least = least.ok_or(VerifyError::NothingToMeasure("a calm layer"))?;
    let i = plate.partition_point(|w| w.centre.x < 2.5);
    let behind = friction(plate[i.min(plate.len() - 1)]);
    let step = long / along as f64;
    let up_to = plate.iter().filter(|w| w.centre.x < 5.0);
    let drag = up_to.map(|w| friction(w) * step).sum::<f64>() / 5.0;
    Ok(run(&mesh, vec![least.centre.x * REYNOLDS, behind, drag]))
}
