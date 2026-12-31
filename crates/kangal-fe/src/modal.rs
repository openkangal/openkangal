// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free vibration: the lowest modes of `K x = omega² M x`, of a held part or
//! of one that floats. Design: `docs/design/simulation-core.md`, "Modes".

use crate::assembly::{stiffness, Graph};
use crate::elements::solids;
use crate::slide::{turn_vector, Axes};
use crate::system::{Equations, Held, SolveOptions};
use crate::{mass, FeError, Problem};
use kangal_field::Mesh;
use kangal_linsolve::{largest_pairs, orthonormal, Csr, Operator, Pencil, SolveError};

/// One mode.
#[derive(Clone, Debug)]
pub struct Vibration {
    /// The square of the angular frequency.
    pub omega2: f64,
    /// The displacement of the nodes, 3 per node, scaled to a modal mass
    /// of 1.
    pub shape: Vec<f64>,
    /// The effective modal mass along x, y and z as a part of the whole mass.
    pub participation: [f64; 3],
}

/// What [`modes`] gives.
#[derive(Clone, Debug)]
pub struct Modes {
    /// The rigid motions nothing holds: they have no frequency and are not
    /// among the modes.
    pub free: usize,
    pub mass: f64,
    /// By rising frequency.
    pub modes: Vec<Vibration>,
}

/// The shift of a floating part, in units of the square of the speed of
/// sound over the size of the part: of the order of the first bending mode of
/// a bar 200 times as long as thick, so well above rounding and below the
/// modes of stouter parts.
pub(crate) const SHIFT: f64 = 1e-3;
/// A mode this low, in the same units, is a rigid motion. (The first mode of
/// a held bar 1000 times as long as thick is 100 times as high.)
const RIGID: f64 = 1e-8;
/// A rigid motion that moves held directions by no more than this part of its
/// largest movement is free: nodes of a round face lie a little off it.
const HELD: f64 = 1e-4;
/// How well the energy of a mode must agree with its frequency.
const AGREES: f64 = 1e-3;

/// The equations as the Lanczos method wants them.
struct Vibrating<'a> {
    equations: &'a Equations,
    mass: &'a Csr,
    held: &'a Held,
    stopped: &'a dyn Fn() -> bool,
}

/// `y = M x` in global axes, all nodes.
fn weigh(mass: &Csr, x: &[f64], y: &mut [f64]) {
    for (r, y) in y.chunks_exact_mut(3).enumerate() {
        let mut s = [0.0; 3];
        for k in mass.indptr[r]..mass.indptr[r + 1] {
            let at = 3 * mass.indices[k] as usize;
            for (s, x) in s.iter_mut().zip(&x[at..at + 3]) {
                *s += mass.vals[k] * x;
            }
        }
        y.copy_from_slice(&s);
    }
}

impl Pencil for Vibrating<'_> {
    fn size(&self) -> usize {
        self.held.fixed.len()
    }

    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        self.equations.solve(b, self.stopped)
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        self.equations.solve_all(b, self.stopped)
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        if self.held.axes.is_empty() {
            weigh(self.mass, x, y);
        } else {
            // The mass is the same in all directions, so it is applied in
            // the global ones.
            let mut turned = x.to_vec();
            turn_vector(&mut turned, &self.held.axes, Axes::to_global);
            weigh(self.mass, &turned, y);
            turn_vector(y, &self.held.axes, Axes::to_local);
        }
        for (y, fixed) in y.iter_mut().zip(&self.held.fixed) {
            if *fixed {
                *y = 0.0;
            }
        }
    }
}

/// The `count` lowest modes of `mesh` with the restraints of `problem` (its
/// loads do not count, and enforced displacements count as zero). Without
/// any restraint the part floats; the rigid motions that are left to it, all
/// six or those the restraints allow, are left out and counted. `density` is in the mass unit that goes
/// with the force and length of the material.
pub fn modes(
    mesh: &Mesh,
    problem: &Problem,
    density: f64,
    count: usize,
    options: &SolveOptions,
) -> Result<Modes, FeError> {
    solids(mesh)?;
    if !(density > 0.0 && density.is_finite()) {
        return Err(FeError::Unsupported);
    }
    let held = Held::of(mesh, problem)?;
    let rigid = left_free(rigid_motions(mesh), &held);
    let floats = !rigid.is_empty();
    let graph = Graph::of(mesh)?;
    let laws = problem.laws(mesh)?;
    let mut k = stiffness(mesh, &laws, &held.axes, &graph, options.stopped)?;
    let weight = mass::assemble(mesh, density, &graph, options.stopped)?;
    drop(graph);

    let unit = problem.material.e / density / size2(&mesh.nodes);
    let shift = if floats { SHIFT * unit } else { 0.0 };
    if floats {
        // Both matrices have the structure of the graph.
        for (k, m) in k.vals.iter_mut().zip(&weight.vals) {
            for i in [0, 4, 8] {
                k[i] += shift * m;
            }
        }
    }
    let equations = Equations::new(mesh, k, &held, options)?;
    let vibrating = Vibrating {
        equations: &equations,
        mass: &weight,
        held: &held,
        stopped: options.stopped,
    };
    let free = rigid.len();
    let rigid = orthonormal(&vibrating, rigid);
    let pairs = largest_pairs(&vibrating, &rigid, count, options.stopped)?;

    let total: f64 = weight.vals.iter().sum();
    let mut out = Vec::with_capacity(pairs.len());
    let mut work = vec![0.0; 3 * mesh.nodes.len()];
    for pair in pairs {
        let mut shape = pair.vector;
        // The vector has mass 1, so its energy is the eigenvalue: a check of
        // the solutions the method was built on.
        equations.matrix.apply(&shape, &mut work);
        let energy: f64 = shape.iter().zip(&work).map(|(x, y)| x * y).sum();
        let omega2 = square(pair.theta, energy, shift, unit)?;
        turn_vector(&mut shape, &held.axes, Axes::to_global);
        weigh(&weight, &shape, &mut work);
        let participation = participation(&work, total);
        out.push(Vibration {
            omega2,
            shape,
            participation,
        });
    }
    out.sort_by(|a, b| a.omega2.total_cmp(&b.omega2));
    Ok(Modes {
        free,
        mass: total,
        modes: out,
    })
}

/// The square of the frequency of a mode from its eigenvalue `theta`, checked
/// against its `energy` with the shift: refused when they do not agree or
/// when it is a rigid motion. `unit` as in [`SHIFT`].
pub(crate) fn square(theta: f64, energy: f64, shift: f64, unit: f64) -> Result<f64, SolveError> {
    let off = (energy * theta - 1.0).abs();
    if off.is_nan() || off > AGREES {
        return Err(SolveError::NoConvergence(off));
    }
    let omega2 = 1.0 / theta - shift;
    // What is no number is no mode either.
    if !(omega2 >= RIGID * unit) {
        return Err(SolveError::NotPositiveDefinite);
    }
    Ok(omega2)
}

/// The effective mass of a mode along x, y and z as a part of the `total`,
/// from its `momentum` `M x`.
pub(crate) fn participation(momentum: &[f64], total: f64) -> [f64; 3] {
    let along = |i: usize| momentum.iter().skip(i).step_by(3).sum::<f64>();
    // `clamp` keeps what is no number; `min` would make the whole of it.
    [0, 1, 2].map(|i| (along(i).powi(2) / total).clamp(0.0, 1.0))
}

/// The square of the diagonal of the box around `nodes`.
pub(crate) fn size2(nodes: &[[f64; 3]]) -> f64 {
    (0..3)
        .map(|i| {
            let along = nodes.iter().map(|p| p[i]);
            let (lo, hi) = along.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
            (hi - lo).powi(2)
        })
        .sum()
}

/// What `held` leaves of the rigid `motions`, along its axes: all the
/// combinations of them that move no held direction.
fn left_free(mut motions: Vec<Vec<f64>>, held: &Held) -> Vec<Vec<f64>> {
    let largest = |m: &[f64]| kangal_field::largest(m.iter().map(|x| x.abs()));
    for m in &mut motions {
        turn_vector(m, &held.axes, Axes::to_local);
        let size = largest(m);
        m.iter_mut().for_each(|x| *x /= size.max(f64::MIN_POSITIVE));
    }
    // One held direction after the other: the motion that goes along it most
    // takes it out of the others and is gone.
    while !motions.is_empty() {
        let along = |m: &Vec<f64>| {
            let fixed = m.iter().zip(&held.fixed).enumerate();
            let on_held = fixed.map(|(i, (x, f))| (if *f { x.abs() } else { 0.0 }, i));
            on_held
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap_or((0.0, 0))
        };
        let most = motions.iter().map(along).enumerate();
        let Some((k, (size, at))) = most.max_by(|a, b| a.1 .0.total_cmp(&b.1 .0)) else {
            break;
        };
        if size <= HELD {
            break;
        }
        let taken = motions.swap_remove(k);
        for m in &mut motions {
            let part = m[at] / taken[at];
            m.iter_mut().zip(&taken).for_each(|(m, t)| *m -= part * t);
        }
    }
    // What rounding left beside a held direction.
    for m in &mut motions {
        for (x, _) in m.iter_mut().zip(&held.fixed).filter(|(_, f)| **f) {
            *x = 0.0;
        }
    }
    motions
}

/// Three translations and three rotations about the middle of the nodes.
fn rigid_motions(mesh: &Mesh) -> Vec<Vec<f64>> {
    let n = mesh.nodes.len().max(1) as f64;
    let middle = [0, 1, 2].map(|i| mesh.nodes.iter().map(|p| p[i]).sum::<f64>() / n);
    let each = |motion: &dyn Fn([f64; 3]) -> [f64; 3]| -> Vec<f64> {
        let nodes = mesh.nodes.iter();
        nodes
            .flat_map(|p| motion([0, 1, 2].map(|i| p[i] - middle[i])))
            .collect()
    };
    vec![
        each(&|_| [1.0, 0.0, 0.0]),
        each(&|_| [0.0, 1.0, 0.0]),
        each(&|_| [0.0, 0.0, 1.0]),
        each(&|p| [0.0, -p[2], p[1]]),
        each(&|p| [p[2], 0.0, -p[0]]),
        each(&|p| [-p[1], p[0], 0.0]),
    ]
}

#[cfg(test)]
#[path = "modal_tests.rs"]
mod tests;
