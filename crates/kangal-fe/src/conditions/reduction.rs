// SPDX-License-Identifier: AGPL-3.0-or-later
//! Supports applied to a matrix: the free movements of the nodes become the
//! unknowns. Works for any symmetric matrix with three rows per node
//! (stiffness, mass, geometric stiffness) and keeps it symmetric. Design:
//! `docs/design/fe-conditions.md`.

use super::supports::NodeDirections;
use super::vector::{add, dot, scale, V3};
use super::{ConditionError, Springs, Supports};
use kangal_linsolve::{Coo, Csr};
use std::collections::BTreeMap;

/// The unknowns of a node: consecutive columns and their directions.
#[derive(Clone, Debug)]
struct Free {
    first: usize,
    directions: Vec<V3>,
}

/// Displacements as `u = enforced + Z q`, `q` being the free movements.
#[derive(Clone, Debug)]
pub struct Reduction {
    nodes: Vec<Free>,
    held: BTreeMap<u32, NodeDirections>,
    enforced: Vec<f64>,
    unknowns: usize,
}

const AXES: [V3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

impl Reduction {
    pub fn new(node_count: usize, supports: &Supports) -> Result<Self, ConditionError> {
        let held = supports.directions(node_count)?;
        let mut nodes = Vec::with_capacity(node_count);
        let mut enforced = vec![0.0; 3 * node_count];
        let mut unknowns = 0;
        for n in 0..node_count {
            let directions = match held.get(&(n as u32)) {
                Some(d) => {
                    let u = d
                        .held
                        .iter()
                        .fold([0.0; 3], |u, (d, v)| add(u, scale(*d, *v)));
                    enforced[3 * n..3 * n + 3].copy_from_slice(&u);
                    d.free.clone()
                }
                None => AXES.to_vec(),
            };
            let first = unknowns;
            unknowns += directions.len();
            nodes.push(Free { first, directions });
        }
        Ok(Reduction {
            nodes,
            held,
            enforced,
            unknowns,
        })
    }

    /// The number of unknowns left.
    pub fn unknowns(&self) -> usize {
        self.unknowns
    }

    /// The displacements the supports enforce, zero elsewhere.
    pub fn enforced(&self) -> &[f64] {
        &self.enforced
    }

    /// `Zᵀ (K + springs) Z`.
    pub fn matrix(&self, k: &Csr, springs: &Springs) -> Result<Csr, ConditionError> {
        self.check(k.nrows)?;
        self.check(k.ncols)?;
        springs.check_nodes(self.nodes.len())?;
        let mut out = Coo::new(self.unknowns, self.unknowns);
        for r in 0..k.nrows {
            for at in k.indptr[r]..k.indptr[r + 1] {
                self.push(&mut out, r, k.indices[at] as usize, k.vals[at]);
            }
        }
        for (a, b, block) in &springs.terms {
            for (i, row) in block.iter().enumerate() {
                for (j, v) in row.iter().enumerate() {
                    self.push(&mut out, 3 * *a as usize + i, 3 * *b as usize + j, *v);
                }
            }
        }
        Ok(out.to_csr())
    }

    fn push(&self, out: &mut Coo, r: usize, c: usize, v: f64) {
        let (a, b) = (&self.nodes[r / 3], &self.nodes[c / 3]);
        for (p, x) in a.directions.iter().enumerate() {
            for (q, y) in b.directions.iter().enumerate() {
                let w = x[r % 3] * y[c % 3];
                if w != 0.0 {
                    out.push(a.first + p, b.first + q, w * v);
                }
            }
        }
    }

    /// `Zᵀ f`: the part of nodal forces that moves the free directions.
    pub fn forces(&self, f: &[f64]) -> Result<Vec<f64>, ConditionError> {
        self.check(f.len())?;
        let mut out = Vec::with_capacity(self.unknowns);
        for (n, f) in self.nodes.iter().zip(f.chunks_exact(3)) {
            out.extend(n.directions.iter().map(|d| dot(*d, [f[0], f[1], f[2]])));
        }
        Ok(out)
    }

    /// `Z q`, three values per node: a mode shape, or with
    /// [`Reduction::enforced`] added the displacement.
    pub fn expand(&self, q: &[f64]) -> Result<Vec<f64>, ConditionError> {
        if q.len() != self.unknowns {
            return Err(ConditionError::WrongLength {
                expected: self.unknowns,
                got: q.len(),
            });
        }
        let mut out = Vec::with_capacity(3 * self.nodes.len());
        for n in &self.nodes {
            let u = n
                .directions
                .iter()
                .zip(&q[n.first..])
                .fold([0.0; 3], |u, (d, q)| add(u, scale(*d, *q)));
            out.extend(u);
        }
        Ok(out)
    }

    /// The part of nodal forces along the held directions: the reactions,
    /// when `f` is what the equations lack.
    pub fn along_held(&self, f: &[f64]) -> Result<Vec<f64>, ConditionError> {
        self.check(f.len())?;
        let mut out = vec![0.0; f.len()];
        for (&node, d) in &self.held {
            let at = 3 * node as usize;
            let v = [f[at], f[at + 1], f[at + 2]];
            let r = d
                .held
                .iter()
                .fold([0.0; 3], |r, (d, _)| add(r, scale(*d, dot(*d, v))));
            out[at..at + 3].copy_from_slice(&r);
        }
        Ok(out)
    }

    fn check(&self, length: usize) -> Result<(), ConditionError> {
        if length == 3 * self.nodes.len() {
            Ok(())
        } else {
            Err(ConditionError::WrongLength {
                expected: 3 * self.nodes.len(),
                got: length,
            })
        }
    }
}
