// SPDX-License-Identifier: AGPL-3.0-or-later
//! Quantities of the contacts as sums over the unknowns: how far the faces
//! overlap and slide at each node. Design:
//! `docs/design/mesh-connections.md`, "Contact".

use super::plan::{ContactNode, ContactPlan};
use super::ContactLaw;
use crate::coupling::transform::Transform;
use std::collections::BTreeMap;

/// A quantity of a node as a sum over the unknowns, and its part that does
/// not depend on them (from enforced displacements).
#[derive(Clone, Debug, Default)]
pub(crate) struct Line {
    pub terms: Vec<(u32, f64)>,
    pub constant: f64,
}

impl Line {
    pub fn of(&self, q: &[f64]) -> f64 {
        self.terms.iter().map(|&(i, c)| c * q[i as usize]).sum()
    }

    pub fn add_to(&self, factor: f64, out: &mut [f64]) {
        for &(i, c) in &self.terms {
            out[i as usize] += factor * c;
        }
    }
}

/// The lines of one node: across the faces, and along them when there is
/// friction.
#[derive(Clone, Debug)]
pub(crate) struct Lines {
    pub across: Line,
    pub along: Option<[Line; 2]>,
    pub area: f64,
}

/// Stiffness taken away along a line: a bolt whose tension is given.
pub(crate) struct Loosened {
    pub line: Line,
    pub stiffness: f64,
}

/// The lines of every node of the contacts over the unknowns of `t`.
pub(crate) fn lines(plans: &[ContactPlan], t: &Transform) -> Vec<Lines> {
    let of = |node: &ContactNode, direction: usize| {
        let mut sum: BTreeMap<u32, f64> = BTreeMap::new();
        let mut constant = 0.0;
        for (n, weights) in &node.weights {
            for (k, w) in weights[direction].into_iter().enumerate() {
                let (row, matrix) = (3 * n + k, t.matrix());
                constant += w * t.constants()[row];
                for at in matrix.indptr[row]..matrix.indptr[row + 1] {
                    *sum.entry(matrix.indices[at]).or_insert(0.0) += w * matrix.vals[at];
                }
            }
        }
        // Rounding would tie freedoms together that have nothing in common.
        let floor = 1e-13 * sum.values().fold(0.0f64, |m, c| m.max(c.abs()));
        let terms = sum.into_iter().filter(|c| c.1.abs() > floor).collect();
        Line { terms, constant }
    };
    let mut out = Vec::new();
    for plan in plans {
        let rubs = plan.law != ContactLaw::Smooth;
        out.extend(plan.nodes.iter().map(|n| Lines {
            across: of(n, 0),
            along: rubs.then(|| [of(n, 1), of(n, 2)]),
            area: n.area,
        }));
    }
    out
}
