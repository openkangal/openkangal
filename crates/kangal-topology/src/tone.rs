// SPDX-License-Identifier: AGPL-3.0-or-later
//! Natural frequencies as a goal (docs/design/topology-optimisation.md,
//! "Frequency"). The mass of faint voxels goes to nothing faster than their
//! stiffness, else they would swing by themselves (Tcherniak, "Topology
//! optimization of resonating structures using SIMP method", 2002). What is
//! made large is a joined value of the lowest ones, which has a slope also
//! where two are equal.

use crate::elastic::{Displacements, Modes, Prepared, Solver};
use crate::limits::slopes_of_energy;
use crate::problem::{Cell, Goal, Problem, TopologyError};
use kangal_voxel::Dense;
use std::f64::consts::TAU;

/// Under this density the mass is bent.
const FAINT: f64 = 0.1;
/// The power that joins the lowest values.
const JOIN: i32 = 8;
/// So many are joined, two more at a time when they lie close together.
const FEW: usize = 6;
const MOST: usize = 12;
/// What a round may leave unbalanced, and the last look.
const ROUND: f64 = 1e-3;
const LAST: f64 = 1e-4;

/// The mass of a density, as a part of full material, and its slope. Value and
/// slope meet at [`FAINT`].
fn mass(d: f64) -> (f64, f64) {
    if d > FAINT {
        (d, 1.0)
    } else {
        let five = d.powi(5);
        ((6e5 - 5e6 * d) * five * d, (3.6e6 - 3.5e7 * d) * five)
    }
}

/// The joined value of the lowest `values`, a little under the lowest, and how
/// it changes with each.
fn joined(values: &[f64]) -> (f64, Vec<f64>) {
    let least = values.iter().copied().fold(f64::INFINITY, f64::min);
    let own: Vec<f64> = values.iter().map(|v| (least / v).powi(JOIN)).collect();
    let sum: f64 = own.iter().sum();
    let joined = least * sum.powf(-1.0 / f64::from(JOIN));
    let slope = values.iter().zip(&own).map(|(v, o)| o / v / sum * joined);
    (joined, slope.collect())
}

fn hertz(value: f64) -> f64 {
    value.max(0.0).sqrt() / TAU
}

/// The vibrations of a part from round to round.
#[derive(Default)]
pub(crate) struct Tones {
    /// So many are joined.
    count: usize,
    near: Vec<Displacements>,
}

/// What a round with vibrations gives.
pub(crate) struct Swung {
    /// Hz, the lowest first.
    pub tones: Vec<f64>,
    /// 1 over the joined value, the smaller the better, s².
    pub slowness: f64,
    /// How much its logarithm falls with each density, through the
    /// stiffness and the mass together.
    pub by_density: Vec<f32>,
}

/// The mass of every displacement, t: an eighth of each voxel at each of its
/// corners, and what the part carries.
fn masses(problem: &Problem, density: &[f32]) -> Vec<f64> {
    let Goal::Highest {
        per_volume,
        carried,
        ..
    } = &problem.goal
    else {
        return Vec::new();
    };
    let model = &problem.model;
    let corner = 0.125 * per_volume * model.frame.cell_volume();
    let mut nodes = vec![0.0; model.node_count()];
    for (e, d) in density.iter().enumerate() {
        if *d > 0.0 && problem.cells[e] != Cell::Empty {
            let own = corner * mass(f64::from(*d)).0;
            for n in model.corner_nodes(e) {
                nodes[n] += own;
            }
        }
    }
    for (n, m) in carried {
        nodes[*n] += m;
    }
    let lattice = model.lattice();
    let mut out = vec![0.0; lattice.size()];
    for (n, m) in nodes.into_iter().enumerate() {
        for c in 0..3 {
            out[lattice.place_of(n, c)] = m;
        }
    }
    out
}

impl Tones {
    fn found(
        &mut self,
        problem: &Problem,
        ready: &mut Prepared,
        density: &[f32],
        residual: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Modes, TopologyError> {
        let mass = masses(problem, density);
        self.count = self.count.max(FEW);
        let found = ready.lowest(&mass, self.count, &self.near, residual, stopped)?;
        self.near.clone_from(&found.shapes);
        Ok(found)
    }

    /// The part with these densities, for which `ready` is.
    pub fn swing(
        &mut self,
        problem: &Problem,
        solver: &Solver,
        ready: &mut Prepared,
        density: &[f32],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Swung, TopologyError> {
        let found = self.found(problem, ready, density, ROUND, stopped)?;
        let own = &found.values[..self.count];
        let (value, slopes) = joined(own);
        let mut by_density = vec![0f32; density.len()];
        let Goal::Highest { per_volume, .. } = &problem.goal else {
            return Err(TopologyError::NoLoad);
        };
        let corner = 0.125 * per_volume * problem.model.frame.cell_volume();
        for ((slope, l), v) in slopes.iter().zip(own).zip(&found.shapes) {
            let part = slope / value;
            let stiff = slopes_of_energy(problem, density, &solver.energies(v, 0), -part);
            for (e, (o, s)) in by_density.iter_mut().zip(stiff).enumerate() {
                *o += s;
                if problem.cells[e] != Cell::Free {
                    continue;
                }
                let way: f64 = (problem.model.corner_nodes(e).iter())
                    .map(|n| solver.at_node(v, *n).length_squared())
                    .sum();
                let steep = mass(f64::from(density[e])).1;
                *o -= (part * l * steep * corner * way) as f32;
            }
        }
        // Another shape may come down between those that are joined.
        if own[self.count - 1] < 2.0 * own[0] {
            self.count = (self.count + 2).min(MOST);
        }
        Ok(Swung {
            tones: own.iter().map(|v| hertz(*v)).collect(),
            slowness: 1.0 / value,
            by_density,
        })
    }

    /// The frequencies and shapes of a finished part; the largest way of a
    /// shape is 1 mm.
    pub fn last(
        &mut self,
        problem: &Problem,
        ready: &mut Prepared,
        density: &[f32],
        stopped: &dyn Fn() -> bool,
    ) -> Result<(Vec<f64>, Vec<Displacements>), TopologyError> {
        let found = self.found(problem, ready, density, LAST, stopped)?;
        let tones = found.values.iter().take(self.count).map(|v| hertz(*v));
        let shapes = found.shapes.into_iter().take(self.count).map(|v| {
            let size = v.largest();
            v.times(if size > 0.0 { 1.0 / size } else { 0.0 })
        });
        Ok((tones.collect(), shapes.collect()))
    }
}

/// The natural frequencies, Hz, of a body that fills `filled` of each voxel,
/// held and carrying what `problem` says, whose goal is [`Goal::Highest`].
pub fn tones_of(
    problem: &Problem,
    filled: &Dense<f32>,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<f64>, TopologyError> {
    if !matches!(problem.goal, Goal::Highest { .. }) {
        return Err(TopologyError::Value("the goal"));
    }
    let share = filled.values().iter().zip(&problem.cells);
    let share = share.map(|(f, c)| match c {
        Cell::Empty => 0.0,
        _ => f.max(problem.run.soft as f32),
    });
    let share = [share.collect::<Vec<f32>>()];
    let solver = Solver::new(&problem.model, &[problem.material])?;
    let mut ready = solver.prepare(&share, stopped)?;
    let found = Tones::default().last(problem, &mut ready, filled.values(), stopped)?;
    Ok(found.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mass_of_faint_voxels_goes_faster_than_their_stiffness() {
        let ((a, da), (b, db)) = (mass(FAINT), mass(FAINT + 1e-12));
        assert!((a - b).abs() < 1e-9 && (da - db).abs() < 1e-6, "{a} {da}");
        assert!(mass(0.01).0 < 1e-6);
        for d in [0.03, 0.07, 0.4] {
            let step = 1e-6;
            let want = (mass(d + step).0 - mass(d - step).0) / (2.0 * step);
            assert!((mass(d).1 - want).abs() < 1e-6 * want.max(1e-3));
        }
    }

    /// Two equal ones lie 8 % over the joined value; the slope is that of
    /// differences.
    #[test]
    fn equal_frequencies_have_a_joined_value() {
        let values = [2.0, 2.0, 3.0, 5.0];
        let (value, slope) = joined(&values);
        assert!((value - 1.82951).abs() < 1e-5, "{value}");
        for n in 0..4 {
            let at = |by: f64| {
                let mut own = values;
                own[n] += by;
                joined(&own).0
            };
            let want = (at(1e-6) - at(-1e-6)) / 2e-6;
            assert!((slope[n] - want).abs() < 1e-7, "{} for {want}", slope[n]);
        }
    }
}
