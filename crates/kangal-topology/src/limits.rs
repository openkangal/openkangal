// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values that are limited and their derivatives by the densities.

use crate::drive::work_of_own;
use crate::elastic::stiffness::{strain_rows, stress_rows};
use crate::elastic::{Displacements, ElasticError, Force, Prepared, Solver, Tolerance};
use crate::problem::{Limit, Problem};
use glam::DVec3;

/// A solution for every load case.
pub(crate) type Answers = Vec<Displacements>;

/// Under this density the stiffness of a part that loads itself goes straight
/// to nothing. With the power alone the weight over the stiffness of a faint
/// voxel grows without an end, and faint voxels take over.
const STRAIGHT: f64 = 0.25;

/// How stiff a density is, as a part of the material.
struct Law {
    power: f64,
    soft: f64,
    straight: f64,
}

impl Law {
    fn of(problem: &Problem) -> Law {
        Law {
            power: problem.run.penalty,
            soft: problem.run.soft,
            straight: if problem.weighs() { STRAIGHT } else { 0.0 },
        }
    }

    fn at(&self, d: f64) -> f64 {
        let own = if d > self.straight {
            d.powf(self.power)
        } else {
            d * self.straight.powf(self.power - 1.0)
        };
        self.soft + (1.0 - self.soft) * own
    }

    fn slope(&self, d: f64) -> f64 {
        let own = if d > self.straight {
            self.power * d.powf(self.power - 1.0)
        } else {
            self.straight.powf(self.power - 1.0)
        };
        (1.0 - self.soft) * own
    }
}

/// The voxels' stiffness, as a part of the material's.
pub(crate) fn stiffness(problem: &Problem, density: &[f32]) -> Vec<f32> {
    let law = Law::of(problem);
    density
        .iter()
        .zip(&problem.cells)
        .map(|(d, c)| {
            if *c == crate::Cell::Empty {
                0.0
            } else {
                law.at(f64::from(*d)) as f32
            }
        })
        .collect()
}

/// Turns energies of whole voxels into derivatives by the densities:
/// `−factor · E′(d) · energy`, so `−factor · p d^(p−1) · energy` as a rule.
pub(crate) fn slopes_of_energy(
    problem: &Problem,
    density: &[f32],
    energy: &[f32],
    factor: f64,
) -> Vec<f32> {
    let law = Law::of(problem);
    density
        .iter()
        .zip(energy)
        .map(|(d, e)| (-factor * law.slope(f64::from(*d)) * f64::from(*e)) as f32)
        .collect()
}

/// The exponent of the mean that stands for the largest stress.
const POWER: f64 = 10.0;
/// Stresses count with the root of the density, so that voxels can empty
/// although the strain in them stays (the relaxation of Bruggi, 2008).
const RELAXED: f64 = 0.5;

fn relaxed(stress: f32, density: f32) -> f64 {
    f64::from(density).powf(RELAXED) * f64::from(stress)
}

/// The voxels without a held or loaded corner. The stress in the others comes
/// from the way they are held. A direction in which every node is held is that
/// of a flat problem and does not count.
pub fn away_from_loads(problem: &Problem) -> Vec<bool> {
    let model = &problem.model;
    let nodes = model.node_count();
    let mut held = vec![[false; 3]; nodes];
    for h in &model.holds {
        for n in &h.nodes {
            for (own, h) in held[*n].iter_mut().zip(h.axes) {
                *own |= h;
            }
        }
    }
    let flat = [0, 1, 2].map(|a| held.iter().all(|h| h[a]));
    let mut marked: Vec<bool> = held
        .iter()
        .map(|h| (0..3).any(|a| h[a] && !flat[a]))
        .collect();
    for (n, _) in problem.loads.iter().flat_map(|l| &l.force.on) {
        marked[*n] = true;
    }
    (0..problem.cells.len())
        .map(|e| !model.corner_nodes(e).iter().any(|n| marked[*n]))
        .collect()
}

/// What the limits need besides the solutions.
pub(crate) struct Watch {
    /// For stress limits: voxels that count. Those with a held or loaded
    /// corner do not: the stress there comes from the way they are held.
    counts: Vec<bool>,
    /// The largest stress over its mean, from the last round.
    peak: Vec<f64>,
}

/// The part of one round with its solutions.
pub(crate) struct Round<'a, 'b> {
    pub problem: &'a Problem,
    pub solver: &'a Solver,
    pub ready: &'a mut Prepared<'b>,
    pub density: &'a [f32],
    pub answers: &'a Answers,
    pub tolerance: Tolerance,
    pub stopped: &'a dyn Fn() -> bool,
}

impl Round<'_, '_> {
    fn solve(&mut self, force: &Force) -> Result<Displacements, ElasticError> {
        self.ready.solve(force, None, self.tolerance, self.stopped)
    }
}

/// A limited value over its limit, less 1, with its derivatives by the
/// densities.
pub(crate) struct Read {
    pub value: f64,
    pub by_density: Vec<f32>,
    /// By the densities the load of the material comes from, which may be
    /// those of another form of the part.
    pub by_weight: Option<Vec<f32>>,
}

impl Watch {
    pub fn new(problem: &Problem, limits: &[Limit]) -> Watch {
        let stress = limits.iter().any(|l| matches!(l, Limit::Stress { .. }));
        Watch {
            counts: if stress {
                away_from_loads(problem)
            } else {
                Vec::new()
            },
            peak: vec![1.0; limits.len()],
        }
    }

    /// Makes room for more limits than it was made for.
    pub fn widen(&mut self, limits: usize) {
        self.peak.resize(limits, 1.0);
    }

    /// The value of a limit as it is, without derivatives.
    pub fn value(
        &self,
        problem: &Problem,
        solver: &Solver,
        limit: &Limit,
        density: &[f32],
        answers: &Answers,
    ) -> f64 {
        let u = &answers[limit.load()];
        match limit {
            Limit::Compliance { .. } => u.compliance,
            Limit::Displacement { reading, .. } => mean(solver, u, reading).abs(),
            Limit::Stress { .. } => {
                let own = |e: usize| density[e] > 1e-3 && self.counts[e];
                let stresses = solver.stresses(u, |e| own(e).then_some(problem.material));
                let all = stresses.von_mises();
                let relaxed = all.iter().zip(density).map(|(s, d)| relaxed(*s, *d));
                relaxed.fold(0.0, kangal_field::larger)
            }
        }
    }

    /// The value of limit `n` over the limit times `ease`, less 1, and its
    /// derivatives.
    pub fn read(
        &mut self,
        round: &mut Round,
        (n, limit): (usize, &Limit),
        ease: f64,
    ) -> Result<Read, ElasticError> {
        let Round {
            problem,
            solver,
            density,
            ..
        } = *round;
        let u = &round.answers[limit.load()];
        let most = limit.at_most() * ease;
        let load = &problem.loads[limit.load()];
        let own = |way: &Displacements, factor: f64| {
            let weighs = !load.own.is_empty();
            weighs.then(|| work_of_own(problem, solver, load, way, factor))
        };
        match limit {
            Limit::Compliance { .. } => Ok(Read {
                value: u.compliance / most - 1.0,
                by_density: slopes_of_energy(problem, density, &solver.energies(u, 0), 1.0 / most),
                by_weight: own(u, 2.0 / most),
            }),
            Limit::Displacement { reading, .. } => {
                let value = mean(solver, u, reading);
                let v = round.solve(reading)?;
                let energy = solver.mutual_energies(u, &v, 0);
                Ok(Read {
                    value: value.abs() / most - 1.0,
                    by_density: slopes_of_energy(problem, density, &energy, value.signum() / most),
                    by_weight: own(&v, value.signum() / most),
                })
            }
            Limit::Stress { .. } => {
                let stress = Stress::new(problem, solver, &self.counts, density, u, most);
                self.peak[n] = 0.5 * (self.peak[n] + stress.peak);
                let peak = self.peak[n];
                let v = round.solve(&stress.pull)?;
                let energy = solver.mutual_energies(u, &v, 0);
                let mut by = slopes_of_energy(problem, density, &energy, peak);
                for (b, own) in by.iter_mut().zip(&stress.by_density) {
                    *b += (peak * f64::from(*own)) as f32;
                }
                Ok(Read {
                    value: peak * stress.mean - 1.0,
                    by_density: by,
                    by_weight: own(&v, peak),
                })
            }
        }
    }
}

/// The displacement `reading` weighs out.
fn mean(solver: &Solver, u: &Displacements, reading: &Force) -> f64 {
    reading
        .on
        .iter()
        .map(|(n, f)| f.dot(solver.at_node(u, *n)))
        .sum()
}

/// The power mean of the relaxed stresses over the limit.
struct Stress {
    mean: f64,
    /// The largest over the mean.
    peak: f64,
    /// The derivatives with the displacements held.
    by_density: Vec<f32>,
    /// The derivatives by the displacements, as forces.
    pull: Force,
}

impl Stress {
    fn new(
        problem: &Problem,
        solver: &Solver,
        counts: &[bool],
        density: &[f32],
        u: &Displacements,
        most: f64,
    ) -> Stress {
        let own = |e: usize| density[e] > 1e-3 && counts[e];
        let stresses = solver.stresses(u, |e| own(e).then_some(problem.material));
        let plain: Vec<f64> = stresses
            .von_mises()
            .iter()
            .map(|s| f64::from(*s) / most)
            .collect();
        let relaxed = |e: usize| f64::from(density[e]).powf(RELAXED) * plain[e];
        let largest = (0..plain.len())
            .map(relaxed)
            .fold(1e-300, kangal_field::larger);
        let sum: f64 = (0..plain.len())
            .map(|e| (relaxed(e) / largest).powf(POWER))
            .sum();
        let mean = largest * sum.powf(1.0 / POWER);
        let rows = stress_rows(&problem.material, &strain_rows([0.0; 3]));
        let mut by_density = vec![0f32; plain.len()];
        let mut nodes = vec![DVec3::ZERO; problem.model.node_count()];
        for e in (0..plain.len()).filter(|&e| plain[e] > 0.0) {
            // d mean / d relaxed.
            let part = (relaxed(e) / mean).powf(POWER - 1.0);
            let d = f64::from(density[e]);
            by_density[e] = (part * RELAXED * d.powf(RELAXED - 1.0) * plain[e]) as f32;
            let s = stresses.values[e].map(f64::from);
            let scale =
                part * d.powf(RELAXED) / (plain[e] * most * most * problem.model.frame.cell);
            let turned = by_stress(s).map(|v| v * scale);
            for (a, node) in problem.model.corner_nodes(e).into_iter().enumerate() {
                let along = |c: usize| -> f64 {
                    rows.iter()
                        .zip(&turned)
                        .map(|(r, t)| r[3 * a + c] * t)
                        .sum()
                };
                nodes[node] += DVec3::new(along(0), along(1), along(2));
            }
        }
        let on = nodes
            .into_iter()
            .enumerate()
            .filter(|(_, f)| *f != DVec3::ZERO)
            .collect();
        Stress {
            mean,
            peak: largest / mean,
            by_density,
            pull: Force { on },
        }
    }
}

/// The derivatives of the stress of von Mises by the six stresses, times
/// that stress.
fn by_stress(s: [f64; 6]) -> [f64; 6] {
    let mean = (s[0] + s[1] + s[2]) / 3.0;
    [
        1.5 * (s[0] - mean),
        1.5 * (s[1] - mean),
        1.5 * (s[2] - mean),
        3.0 * s[3],
        3.0 * s[4],
        3.0 * s[5],
    ]
}

#[cfg(test)]
#[path = "limits_tests.rs"]
mod tests;
