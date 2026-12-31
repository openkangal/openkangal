// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of a structure with what is added to its stiffness, without
//! the freedoms that are held or follow others, and their solution.

use super::parts::Added;
use super::{LoadedError, Subject};
use crate::assembly::{stiffness, Graph};
use crate::conditions::Springs;
use crate::coupling::Transform;
use crate::slide::{turn_vector, Axes};
use crate::system::{Equations, Held, SolveOptions};
use crate::FeError;
use kangal_linsolve::{Analysis, BlockCsr, Cholesky, Coo, Csr, Operator, SolveError};
use std::collections::BTreeMap;

/// A symmetric positive definite matrix over the unknowns.
pub(super) struct Assembled {
    form: Form,
}

enum Form {
    /// Three unknowns per node in the axes of the node, the held ones zero.
    One {
        held: Held,
        equations: Equations,
    },
    Joined(Reduced),
}

/// Equations between freedoms resolved.
struct Reduced {
    transform: Transform,
    matrix: Csr,
    factor: Cholesky,
}

impl Assembled {
    /// Assembles and factorises the stiffness of `subject` with `added`.
    pub fn new(
        subject: &Subject,
        added: &Added,
        options: &SolveOptions,
    ) -> Result<Assembled, LoadedError> {
        let form = match subject {
            Subject::One { mesh, problem } => {
                let held = Held::of(mesh, problem)?;
                let (laws, graph) = (problem.laws(mesh)?, Graph::of(mesh)?);
                let mut k = stiffness(mesh, &laws, &held.axes, &graph, options.stopped)?;
                if let Some(more) = added.of_body(0) {
                    add_turned(&mut k, &more, &held.axes);
                }
                let equations = Equations::new(mesh, k, &held, options)?;
                Form::One { held, equations }
            }
            Subject::Joined(model) => {
                let system = model.assemble_with(options.stopped)?;
                let mut all = with(system.stiffness, added, system.meshes.len());
                if let Some(more) = added.beside() {
                    all = all.sum(&more);
                }
                Form::Joined(Reduced::new(&all, system.transform, options)?)
            }
            Subject::Wave { sector, h } => {
                let (mesh, copies) = (sector.mesh, sector.copies(*h));
                let (laws, graph) = (sector.problem.laws(mesh)?, Graph::of(mesh)?);
                let k = stiffness(mesh, &laws, &BTreeMap::new(), &graph, options.stopped)?;
                let all = side_by_side(std::iter::repeat_n(&k, copies), 0);
                let all = with(all, added, copies);
                let all = match sector.springs {
                    Some(springs) => all.sum(&beds(springs, mesh.nodes.len(), copies)?),
                    None => all,
                };
                Form::Joined(Reduced::new(&all, sector.transform(*h)?, options)?)
            }
        };
        Ok(Assembled { form })
    }

    /// The number of unknowns.
    pub fn size(&self) -> usize {
        match &self.form {
            Form::One { held, .. } => held.fixed.len(),
            Form::Joined(r) => r.matrix.nrows,
        }
    }

    /// The displacements of all freedoms, global axes: the nodes first.
    pub fn expand(&self, q: &[f64]) -> Vec<f64> {
        match &self.form {
            Form::One { held, .. } => {
                let mut u = q.to_vec();
                turn_vector(&mut u, &held.axes, Axes::to_global);
                u
            }
            Form::Joined(r) => r.transform.expand_change(q),
        }
    }

    /// Forces on all freedoms as forces on the unknowns.
    pub fn gather(&self, f: &[f64]) -> Vec<f64> {
        match &self.form {
            Form::One { held, .. } => {
                let mut b = f.to_vec();
                turn_vector(&mut b, &held.axes, Axes::to_local);
                for (b, fixed) in b.iter_mut().zip(&held.fixed) {
                    if *fixed {
                        *b = 0.0;
                    }
                }
                b
            }
            Form::Joined(r) => r.transform.gather(f),
        }
    }

    pub fn solve_all(
        &self,
        b: &[Vec<f64>],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<Vec<f64>>, SolveError> {
        match &self.form {
            Form::One { equations, .. } => equations.solve_all(b, stopped),
            Form::Joined(r) => r.factor.solve_all(b),
        }
    }

    pub fn apply(&self, q: &[f64], out: &mut [f64]) {
        match &self.form {
            Form::One { equations, .. } => equations.matrix.apply(q, out),
            Form::Joined(r) => r.matrix.matvec(q, out),
        }
    }
}

impl Reduced {
    fn new(
        stiffness: &Csr,
        transform: Transform,
        options: &SolveOptions,
    ) -> Result<Reduced, LoadedError> {
        let matrix = transform.reduce_matrix(stiffness);
        let analysis = Analysis::of(&matrix)?;
        if analysis.bytes() > options.memory {
            return Err(SolveError::TooLarge(analysis.bytes()).into());
        }
        let factor = analysis.factor(&matrix, options.stopped)?;
        Ok(Reduced {
            transform,
            matrix,
            factor,
        })
    }
}

/// `k += T more Tᵀ`, `T` turning into the axes of each node.
fn add_turned(k: &mut BlockCsr, more: &BlockCsr, axes: &BTreeMap<u32, Axes>) {
    for r in 0..k.rows() {
        for at in k.indptr[r]..k.indptr[r + 1] {
            let mut b = more.vals[at];
            if let Some(ax) = axes.get(&(r as u32)) {
                for j in 0..3 {
                    let v = ax.to_local([b[j], b[3 + j], b[6 + j]]);
                    (0..3).for_each(|i| b[3 * i + j] = v[i]);
                }
            }
            if let Some(ax) = axes.get(&k.indices[at]) {
                for i in 0..3 {
                    let v = ax.to_local([b[3 * i], b[3 * i + 1], b[3 * i + 2]]);
                    b[3 * i..3 * i + 3].copy_from_slice(&v);
                }
            }
            k.vals[at].iter_mut().zip(b).for_each(|(k, b)| *k += b);
        }
    }
}

/// The stiffness of all `bodies` with what is added to it.
fn with(stiffness: Csr, added: &Added, bodies: usize) -> Csr {
    let more: Option<Vec<BlockCsr>> = (0..bodies).map(|b| added.of_body(b)).collect();
    match more {
        Some(more) => stiffness.sum(&side_by_side(&more, stiffness.nrows)),
        None => stiffness,
    }
}

/// The stiffness of `springs` under each copy of a body with `nodes` nodes.
fn beds(springs: &Springs, nodes: usize, copies: usize) -> Result<Csr, LoadedError> {
    if springs.check_nodes(nodes).is_err() {
        return Err(FeError::BadReference.into());
    }
    let size = 3 * nodes * copies;
    let mut out = Coo::new(size, size);
    for copy in 0..copies {
        springs.add_at((copy * nodes) as u32, &mut out);
    }
    Ok(out.to_csr())
}

/// The matrices of the bodies along the diagonal of one with `size` rows at
/// least.
pub(super) fn side_by_side<'a>(bodies: impl IntoIterator<Item = &'a BlockCsr>, size: usize) -> Csr {
    let mut out = Csr {
        nrows: 0,
        ncols: 0,
        indptr: vec![0],
        indices: Vec::new(),
        vals: Vec::new(),
    };
    for own in bodies {
        let first = (out.indptr.len() - 1) as u32;
        for r in 0..own.rows() {
            for i in 0..3 {
                for k in own.indptr[r]..own.indptr[r + 1] {
                    for j in 0..3 {
                        out.indices.push(first + 3 * own.indices[k] + j as u32);
                        out.vals.push(own.vals[k][3 * i + j]);
                    }
                }
                out.indptr.push(out.indices.len());
            }
        }
    }
    let size = size.max(out.indptr.len() - 1);
    out.indptr.resize(size + 1, out.indices.len());
    (out.nrows, out.ncols) = (size, size);
    out
}
