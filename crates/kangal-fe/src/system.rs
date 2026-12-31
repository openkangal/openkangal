// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of a mesh with its restraints and the choice of how they
//! are solved: a factorisation, or on large parabolic meshes conjugate
//! gradients with the two-level preconditioner or on a graphics card. Shared by the static and the
//! modal solution. Design: `docs/design/simulation-core.md`.

use crate::elements::is_parabolic;
use crate::slide::{node_axes, Axes};
use crate::together::together;
use crate::{coarse, FeError, Problem};
use kangal_field::Mesh;
use kangal_linsolve::place::{Iterated, Node};
use kangal_linsolve::{never, Analysis, BlockCsr, Cholesky, SolveError};
use std::collections::BTreeMap;

/// How large systems are solved, and who may stop it.
#[derive(Clone, Copy)]
pub struct SolveOptions<'a> {
    /// Parabolic meshes with more corner nodes are solved by iteration.
    /// Linear ones are always factorised: their equations are as many as the
    /// coarse ones of the iteration.
    pub direct_corner_nodes: usize,
    /// The largest factor in bytes. A parabolic mesh whose own factor would
    /// be larger is solved by iteration too; one whose coarse factor would be
    /// larger is refused (`SolveError::TooLarge`).
    pub memory: usize,
    /// Asked often; `true` ends the solution with `SolveError::Stopped`.
    pub stopped: &'a dyn Fn() -> bool,
}

/// Always the factorisation, whatever it needs.
impl Default for SolveOptions<'_> {
    fn default() -> Self {
        SolveOptions {
            direct_corner_nodes: usize::MAX,
            memory: usize::MAX,
            stopped: &never,
        }
    }
}

/// The error of the iteration, relative, in energy and in force.
pub(crate) const TOLERANCE: f64 = 1e-10;
/// Some tens are enough for elements of a good shape, some hundreds for flat
/// ones in thin walls (docs/design/simulation-core.md has a table).
pub(crate) const ITERATIONS: usize = 2000;

/// The number of corner nodes.
pub fn corner_nodes(mesh: &Mesh) -> usize {
    let mut corner = vec![false; mesh.nodes.len()];
    for (_, ty, conn) in mesh.elements() {
        for &n in &conn[..ty.corner_count()] {
            corner[n as usize] = true;
        }
    }
    corner.into_iter().filter(|c| *c).count()
}

/// The restraints of a problem per unknown (3 per node, each node in its own
/// axes where it has some).
pub(crate) struct Held {
    pub axes: BTreeMap<u32, Axes>,
    pub fixed: Vec<bool>,
    /// The displacement of the fixed unknowns; 0 elsewhere.
    pub value: Vec<f64>,
}

impl Held {
    pub fn of(mesh: &Mesh, problem: &Problem) -> Result<Held, FeError> {
        let axes = node_axes(problem)?;
        if axes.keys().any(|&n| n as usize >= mesh.nodes.len()) {
            return Err(FeError::BadReference);
        }
        let mut fixed = vec![false; 3 * mesh.nodes.len()];
        let mut value = vec![0.0; 3 * mesh.nodes.len()];
        for r in &problem.restraints {
            if r.node as usize >= mesh.nodes.len() || r.dof > 2 {
                return Err(FeError::BadReference);
            }
            if !axes.contains_key(&r.node) {
                let at = 3 * r.node as usize + r.dof as usize;
                fixed[at] = true;
                value[at] = r.value;
            }
        }
        for (&node, ax) in &axes {
            let at = 3 * node as usize;
            fixed[at..at + ax.blocked].fill(true);
        }
        Ok(Held { axes, fixed, value })
    }

    /// The nodes of `mesh` as an iteration on a graphics card must know them.
    fn nodes(&self, mesh: &Mesh) -> Vec<Node> {
        let of = |(i, place): (usize, &[f64; 3])| Node {
            place: *place,
            axes: self.axes.get(&(i as u32)).map(|a| a.rows),
            turns: false,
            held: std::array::from_fn(|k| self.fixed[3 * i + k]),
        };
        mesh.nodes.iter().enumerate().map(of).collect()
    }
}

enum Method {
    /// The factor over the free unknowns, and the number of each.
    Direct(Cholesky, Vec<Option<u32>>),
    Iterative(Iterated),
}

/// The equations with the fixed unknowns taken out, ready to be solved for
/// any right-hand side.
pub(crate) struct Equations {
    pub matrix: BlockCsr,
    method: Method,
}

impl Equations {
    /// Takes the fixed unknowns out of `matrix` and prepares the solution.
    pub fn new(
        mesh: &Mesh,
        mut matrix: BlockCsr,
        held: &Held,
        options: &SolveOptions,
    ) -> Result<Equations, FeError> {
        matrix.hold(&held.fixed);
        let parabolic = is_parabolic(mesh);
        if !parabolic || corner_nodes(mesh) <= options.direct_corner_nodes {
            let mut count = 0;
            let index: Vec<Option<u32>> = (held.fixed.iter())
                .map(|fixed| {
                    (!fixed).then(|| {
                        count += 1;
                        count - 1
                    })
                })
                .collect();
            let free = matrix.lower(&index);
            let analysis = Analysis::of(&free)?;
            if analysis.bytes() <= options.memory {
                let factor = analysis.factor(&free, options.stopped)?;
                let method = Method::Direct(factor, index);
                return Ok(Equations { matrix, method });
            }
            if !parabolic {
                return Err(SolveError::TooLarge(analysis.bytes()).into());
            }
        }
        let iterated = Iterated::new(
            &matrix,
            coarse::prolongation(mesh, held),
            || held.nodes(mesh),
            options.memory,
            options.stopped,
        )?;
        let method = Method::Iterative(iterated);
        Ok(Equations { matrix, method })
    }

    /// The solution for `b`; the fixed entries are 0 in both.
    pub fn solve(&self, b: &[f64], stopped: &dyn Fn() -> bool) -> Result<Vec<f64>, SolveError> {
        match &self.method {
            Method::Direct(factor, index) => Ok(all_of(index, &factor.solve(&free_of(index, b))?)),
            Method::Iterative(iterated) => {
                iterated.solve(&self.matrix, b, TOLERANCE, ITERATIONS, stopped)
            }
        }
    }

    /// [`Equations::solve`] for several right sides.
    pub fn solve_all(
        &self,
        b: &[Vec<f64>],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<Vec<f64>>, SolveError> {
        match self.method {
            Method::Direct(ref factor, ref index) => {
                let free: Vec<Vec<f64>> = b.iter().map(|b| free_of(index, b)).collect();
                let solved = factor.solve_all(&free)?;
                Ok(solved.iter().map(|x| all_of(index, x)).collect())
            }
            // A card does one after the other.
            Method::Iterative(ref i) if i.is_elsewhere() => {
                b.iter().map(|b| self.solve(b, stopped)).collect()
            }
            Method::Iterative(_) => together(b, stopped, |b, stopped| self.solve(b, stopped)),
        }
    }
}

/// The entries of the free unknowns.
fn free_of(index: &[Option<u32>], all: &[f64]) -> Vec<f64> {
    let numbered = all.iter().zip(index).filter(|(_, i)| i.is_some());
    numbered.map(|(x, _)| *x).collect()
}

/// The other way round; the fixed ones are 0.
fn all_of(index: &[Option<u32>], free: &[f64]) -> Vec<f64> {
    let entry = |i: &Option<u32>| i.map_or(0.0, |i| free[i as usize]);
    index.iter().map(entry).collect()
}
