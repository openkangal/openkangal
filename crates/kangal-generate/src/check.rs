// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the way from densities to a body has changed.

use kangal_topology::elastic::{Displacements, ElasticError, Solver, Tolerance};
use kangal_topology::{away_from_loads, Cell, Outcome, Problem};
use kangal_voxel::parts::parts;
use kangal_voxel::Dense;

/// The smooth body beside the densities it came from, on the same voxels.
#[derive(Clone, Debug, PartialEq)]
pub struct Rechecked {
    /// For every load case, N mm: of the densities and of the body.
    pub compliance: Vec<[f64; 2]>,
    /// The largest stress of von Mises for every load case, MPa, away from
    /// loads and supports.
    pub stress: Vec<[f64; 2]>,
    /// The filled part of the design space.
    pub volume: [f64; 2],
    /// Separate pieces of the body.
    pub pieces: usize,
}

impl Rechecked {
    /// How much softer the body is in the load case it suffers most in, as
    /// a part: 0.05 for five per cent; negative when it is stiffer.
    pub fn softer(&self) -> f64 {
        let own = self.compliance.iter().map(|[a, b]| b / a - 1.0);
        own.fold(f64::NEG_INFINITY, f64::max)
    }
}

/// A voxel this full has a stress of its own.
const FULL: f32 = 0.9;

/// Computes the body that fills `filled` of each voxel under the loads of
/// `problem` and compares it with `outcome`.
pub fn recheck(
    problem: &Problem,
    outcome: &Outcome,
    filled: &Dense<f32>,
    stopped: &dyn Fn() -> bool,
) -> Result<Rechecked, ElasticError> {
    let solver = Solver::new(&problem.model, &[problem.material])?;
    // Empty voxels stay as soft as they were: enough to carry a loaded corner the
    // surface has left.
    let soft = problem.run.soft as f32;
    let share: Vec<f32> = filled
        .values()
        .iter()
        .zip(&problem.cells)
        .map(|(f, c)| if *c == Cell::Empty { *f } else { f.max(soft) })
        .collect();
    let share = [share];
    let mut ready = solver.prepare(&share, stopped)?;
    let away = away_from_loads(problem);
    let largest = |u: &Displacements, density: &[f32]| {
        let own = |e: usize| (density[e] >= FULL && away[e]).then_some(problem.material);
        let all = solver.stresses(u, own).von_mises();
        f64::from(all.into_iter().fold(0.0, f32::max))
    };
    let mut out = Rechecked {
        compliance: Vec::new(),
        stress: Vec::new(),
        volume: [0.0; 2],
        pieces: parts(filled, |f| f > 0.5).sizes.len(),
    };
    for (load, before) in problem.loads.iter().zip(&outcome.answers) {
        let force = problem.force_on(load, filled.values());
        let u = ready.solve(&force, Some(before), Tolerance::default(), stopped)?;
        out.compliance.push([before.compliance, u.compliance]);
        out.stress.push([
            largest(before, outcome.density.values()),
            largest(&u, filled.values()),
        ]);
    }
    let space = problem.cells.iter().filter(|c| **c != Cell::Empty).count() as f64;
    out.volume = [outcome.density.values(), filled.values()]
        .map(|v| v.iter().map(|d| f64::from(*d)).sum::<f64>() / space);
    Ok(out)
}
