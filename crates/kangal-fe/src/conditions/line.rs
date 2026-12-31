// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads along edges. A mesh stores the nodes of an edge without their
//! order, so the pieces of the curve are found from the elements first.
//! Design: `docs/design/fe-conditions.md`.

use super::quadrature::visit_curve;
use super::vector::{finite, scale, V3};
use super::{position, solids, ConditionError, LoadVector};
use kangal_field::Mesh;
use std::collections::{BTreeMap, BTreeSet};

/// An element edge on a curve.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EdgeSegment {
    pub ends: [u32; 2],
    /// The mid node of a parabolic mesh.
    pub middle: Option<u32>,
}

impl EdgeSegment {
    pub(crate) fn nodes(&self) -> impl Iterator<Item = u32> {
        self.ends.into_iter().chain(self.middle)
    }

    pub(crate) fn positions(&self, mesh: &Mesh) -> Result<Vec<V3>, ConditionError> {
        self.nodes().map(|n| position(mesh, n)).collect()
    }
}

/// The element edges on the curve or curves whose nodes are `nodes` (a node
/// set of a B-rep edge). In a parabolic mesh the mid node must be among
/// them too, so a chord across a curve is not taken for a piece of it.
/// Refuses nodes that branch: they are a face, or a curve so coarsely
/// divided that linear elements cannot tell.
pub fn edge_segments(mesh: &Mesh, nodes: &[u32]) -> Result<Vec<EdgeSegment>, ConditionError> {
    let block = solids(mesh)?;
    let chosen: BTreeSet<u32> = nodes.iter().copied().collect();
    let mut found = BTreeSet::new();
    for (_, ty, conn) in block.all() {
        for (k, &(a, b)) in ty.edges().iter().enumerate() {
            let (a, b) = (conn[a], conn[b]);
            let middle = conn.get(ty.corner_count() + k).copied();
            if [Some(a), Some(b), middle]
                .into_iter()
                .flatten()
                .all(|n| chosen.contains(&n))
            {
                found.insert(EdgeSegment {
                    ends: [a.min(b), a.max(b)],
                    middle,
                });
            }
        }
    }
    if found.is_empty() {
        return Err(ConditionError::Empty("edges"));
    }
    let mut at_node: BTreeMap<u32, usize> = BTreeMap::new();
    for n in found.iter().flat_map(|s| s.ends) {
        *at_node.entry(n).or_default() += 1;
    }
    if at_node.values().any(|&n| n > 2) {
        return Err(ConditionError::NotACurve);
    }
    Ok(found.into_iter().collect())
}

/// Force per length `value(position)` in N/mm along the segments.
pub fn line_load(
    mesh: &Mesh,
    segments: &[EdgeSegment],
    value: impl Fn([f64; 3]) -> [f64; 3],
) -> Result<LoadVector, ConditionError> {
    if segments.is_empty() {
        return Err(ConditionError::Empty("edges"));
    }
    let mut out = LoadVector::zero(mesh);
    for s in segments {
        visit_curve(&s.positions(mesh)?, |n, x, dl| {
            let force = scale(value(x), dl);
            for (node, n) in s.nodes().zip(n) {
                out.push(node, scale(force, *n));
            }
        });
    }
    out.checked("the value of the load")
}

/// Spreads the total `force` (N) evenly along the segments.
pub fn force_on_edge(
    mesh: &Mesh,
    segments: &[EdgeSegment],
    force: [f64; 3],
) -> Result<LoadVector, ConditionError> {
    if !finite(force) {
        return Err(ConditionError::BadValue("the force"));
    }
    if segments.is_empty() {
        return Err(ConditionError::Empty("edges"));
    }
    let mut length = 0.0;
    for s in segments {
        visit_curve(&s.positions(mesh)?, |_, _, dl| length += dl);
    }
    if !(length > 0.0) {
        return Err(ConditionError::Degenerate);
    }
    line_load(mesh, segments, |_| scale(force, 1.0 / length))
}
