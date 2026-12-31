// SPDX-License-Identifier: AGPL-3.0-or-later
//! Elastic supports: springs at points, between points and along edges, and
//! an elastic foundation under faces, as consistent stiffness terms. Design:
//! `docs/design/fe-conditions.md`.

use super::line::EdgeSegment;
use super::quadrature::{visit_curve, visit_faces};
use super::vector::{add, from_axes, scale, sub, times, unit, M3, V3};
use super::{position, AxisSystem, ConditionError, LoadVector, Side};
use crate::face_shape::FACE_NODES;
use crate::FeError;
use kangal_field::Mesh;
use kangal_linsolve::Coo;

/// Stiffness terms to add to the matrix of the part.
#[derive(Clone, Debug, Default)]
pub struct Springs {
    /// `(row node, column node, block)`; the whole symmetric matrix.
    pub(crate) terms: Vec<(u32, u32, M3)>,
}

fn times_scalar(m: &M3, s: f64) -> M3 {
    m.map(|r| scale(r, s))
}

fn check(k: &[f64]) -> Result<(), ConditionError> {
    if k.iter().all(|k| *k >= 0.0 && k.is_finite()) {
        Ok(())
    } else {
        Err(ConditionError::BadValue("the stiffness"))
    }
}

impl Springs {
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// Adds the springs of `other`.
    pub fn add(&mut self, other: &Springs) {
        self.terms.extend_from_slice(&other.terms);
    }

    /// Springs from `node` to the ground with a stiffness (N/mm) along each
    /// direction of `axes`.
    pub fn at_node(
        &mut self,
        mesh: &Mesh,
        node: u32,
        axes: &AxisSystem,
        stiffness: [f64; 3],
    ) -> Result<(), ConditionError> {
        check(&stiffness)?;
        let axes = axes
            .at(position(mesh, node)?)
            .ok_or(ConditionError::NodeOnAxis(node))?;
        self.terms.push((node, node, from_axes(&axes, stiffness)));
        Ok(())
    }

    /// A spring of `stiffness` (N/mm) along the line from node `a` to `b`.
    pub fn between(
        &mut self,
        mesh: &Mesh,
        a: u32,
        b: u32,
        stiffness: f64,
    ) -> Result<(), ConditionError> {
        check(&[stiffness])?;
        let along =
            unit(sub(position(mesh, b)?, position(mesh, a)?)).ok_or(ConditionError::Degenerate)?;
        let k = from_axes(&[along, [0.0; 3], [0.0; 3]], [stiffness, 0.0, 0.0]);
        let minus = times_scalar(&k, -1.0);
        self.terms
            .extend([(a, a, k), (b, b, k), (a, b, minus), (b, a, minus)]);
        Ok(())
    }

    /// Springs along an edge: a stiffness per length (N/mm²) along each
    /// direction of `axes`.
    pub fn along_edge(
        &mut self,
        mesh: &Mesh,
        segments: &[EdgeSegment],
        axes: &AxisSystem,
        stiffness: [f64; 3],
    ) -> Result<(), ConditionError> {
        check(&stiffness)?;
        if segments.is_empty() {
            return Err(ConditionError::Empty("edges"));
        }
        for s in segments {
            let nodes: Vec<u32> = s.nodes().collect();
            let mut blocks = [[[0.0; 3]; 3]; 9];
            let mut on_axis = false;
            visit_curve(&s.positions(mesh)?, |n, x, dl| match axes.at(x) {
                Some(axes) => {
                    accumulate(&mut blocks, n, &from_axes(&axes, scale(stiffness, dl)));
                }
                None => on_axis = true,
            });
            if on_axis {
                return Err(ConditionError::NodeOnAxis(s.ends[0]));
            }
            self.push_blocks(&nodes, &blocks);
        }
        Ok(())
    }

    /// An elastic foundation: a stiffness per area (N/mm³) across the faces
    /// and along them. It also pulls; [`super::Rests`] only presses.
    pub fn foundation(
        &mut self,
        mesh: &Mesh,
        faces: &[Side],
        across: f64,
        along: f64,
    ) -> Result<(), ConditionError> {
        check(&[across, along])?;
        if faces.is_empty() {
            return Err(ConditionError::Empty("faces"));
        }
        for face in faces {
            let mut nodes: Vec<u32> = Vec::new();
            let mut blocks = [[[0.0; 3]; 3]; FACE_NODES * FACE_NODES];
            visit_faces(mesh, std::slice::from_ref(face), None, |p| {
                if nodes.is_empty() {
                    nodes.extend(p.nodes);
                }
                let mut k = from_axes(
                    &[p.normal, [0.0; 3], [0.0; 3]],
                    [(across - along) * p.da, 0.0, 0.0],
                );
                for (i, row) in k.iter_mut().enumerate() {
                    row[i] += along * p.da;
                }
                accumulate(&mut blocks, p.n, &k);
            })?;
            self.push_blocks(&nodes, &blocks);
        }
        Ok(())
    }

    pub(super) fn push_blocks(&mut self, nodes: &[u32], blocks: &[M3]) {
        for (i, &a) in nodes.iter().enumerate() {
            for (j, &b) in nodes.iter().enumerate() {
                self.terms.push((a, b, blocks[i * nodes.len() + j]));
            }
        }
    }

    /// Checks the nodes against the mesh the matrix is made for.
    pub(crate) fn check_nodes(&self, count: usize) -> Result<(), ConditionError> {
        if self.terms.iter().all(|t| (t.0.max(t.1) as usize) < count) {
            Ok(())
        } else {
            Err(FeError::BadReference.into())
        }
    }

    /// Adds the terms to a matrix with three rows per node.
    pub fn add_to(&self, matrix: &mut Coo) {
        self.add_at(0, matrix);
    }

    /// The same for a mesh whose first node is node `first` of the matrix.
    pub(crate) fn add_at(&self, first: u32, matrix: &mut Coo) {
        for (a, b, k) in &self.terms {
            let at = [a, b].map(|n| 3 * (first + n) as usize);
            for (i, row) in k.iter().enumerate() {
                for (j, v) in row.iter().enumerate() {
                    if *v != 0.0 {
                        matrix.push(at[0] + i, at[1] + j, *v);
                    }
                }
            }
        }
    }

    /// The force of the springs on the part at `displacement` (three values
    /// per node).
    pub fn force(&self, displacement: &[f64]) -> Result<LoadVector, ConditionError> {
        self.check_nodes(displacement.len() / 3)?;
        let mut out = LoadVector::from_values(vec![0.0; displacement.len()]);
        for (a, b, k) in &self.terms {
            let at = 3 * *b as usize;
            let u: V3 = [displacement[at], displacement[at + 1], displacement[at + 2]];
            out.push(*a, scale(times(k, u), -1.0));
        }
        Ok(out)
    }
}

/// Adds `n_a n_b k` to the block of each pair of nodes.
pub(super) fn accumulate(blocks: &mut [M3], n: &[f64], k: &M3) {
    for (i, a) in n.iter().enumerate() {
        for (j, b) in n.iter().enumerate() {
            let block = &mut blocks[i * n.len() + j];
            for (row, r) in block.iter_mut().zip(k) {
                *row = add(*row, scale(*r, a * b));
            }
        }
    }
}
