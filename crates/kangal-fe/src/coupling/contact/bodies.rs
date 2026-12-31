// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the steps of a contact ask of the bodies: how far the lines moved,
//! what is not in balance, and the next step for a given stiffness of the
//! nodes. Two ways answer: `between.rs` with a full matrix between the lines,
//! `whole.rs` with all unknowns, where so many lines have no room in a full
//! matrix. Design: `docs/design/mesh-connections.md`, "Contact".

use super::lines::Lines;
use kangal_linsolve::SolveError;

/// The bodies during the steps of a contact. A run begins with
/// [`Bodies::begin`]; [`Bodies::place`] then starts steps at some state, and
/// [`Bodies::follow`] ends them.
pub(crate) trait Bodies {
    /// The lines of each node of the contacts.
    fn nodes(&self) -> &[Lines];

    /// The number of the first line of each node, and that of all lines.
    fn first(&self) -> &[usize];

    /// The number of the unknowns.
    fn size(&self) -> usize;

    /// Begins a phase of the loads in which the bolts are `loose` or not.
    fn begin(&mut self, loose: bool) -> Result<(), SolveError>;

    /// The stiffness of the bodies in this phase times `q`.
    fn product(&self, q: &[f64]) -> Vec<f64>;

    /// The rounding of [`Bodies::product`], relative to the precision.
    fn magnitude(&self, q: &[f64]) -> f64;

    /// Starts steps where the forces `left` on the unknowns are not in
    /// balance.
    fn place(&mut self, left: Vec<f64>) -> Result<(), SolveError>;

    /// How far each line moved since.
    fn moved(&self) -> &[f64];

    /// The size of the forces that are not in balance now that those of the
    /// contacts fell by `change` along the lines.
    fn left(&mut self, change: &[f64]) -> f64;

    /// What of it can be rounding.
    fn rounding(&self) -> f64;

    /// The step that would balance what [`Bodies::left`] found, if each node
    /// kept its stiffness.
    fn step(&mut self, nodes: Vec<[f64; 4]>) -> Result<Step, SolveError>;

    /// Goes this part of the step.
    fn take(&mut self, step: &Step, part: f64);

    /// The change of the unknowns since [`Bodies::place`], when the forces of
    /// the contacts fell by `change`.
    fn follow(&self, change: &[f64]) -> Result<Vec<f64>, SolveError>;
}

/// A step, not taken yet.
pub(crate) struct Step {
    /// Of the lines.
    pub motion: Vec<f64>,
    /// Of the unknowns the way works with, when these are not the lines.
    pub whole: Vec<f64>,
    /// The work of what is not in balance along the step.
    pub work: f64,
    /// Twice the energy the step alone stores in the bodies.
    pub energy: f64,
}

/// The number of the first line of each node, and that of all lines.
pub(super) fn numbers(nodes: &[Lines]) -> Vec<usize> {
    let mut first = vec![0];
    for node in nodes {
        let count = if node.along.is_some() { 3 } else { 1 };
        first.push(first[first.len() - 1] + count);
    }
    first
}

/// Adds forces along the lines to the forces `out` on the unknowns.
pub(super) fn spread(nodes: &[Lines], first: &[usize], forces: &[f64], out: &mut [f64]) {
    for (l, &first) in nodes.iter().zip(first) {
        l.across.add_to(forces[first], out);
        if let Some(along) = &l.along {
            along[0].add_to(forces[first + 1], out);
            along[1].add_to(forces[first + 2], out);
        }
    }
}

pub(super) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub(crate) fn size(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

pub(super) fn add(to: &mut [f64], part: f64, what: &[f64]) {
    to.iter_mut().zip(what).for_each(|(a, b)| *a += part * b);
}
