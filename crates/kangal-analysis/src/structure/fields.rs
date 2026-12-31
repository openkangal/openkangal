// SPDX-License-Identifier: AGPL-3.0-or-later
//! Displacements and stresses at nodes as the result other cases give, so
//! everything that draws or measures one works on them.

use super::linear::Shape;
use crate::compute::largest;
use crate::StaticResult;
use glam::DVec3;

/// What a case that is not at rest says about its forces: nothing.
pub(super) fn field(
    shape: &Shape,
    displacement: Vec<DVec3>,
    stress: Vec<[f64; 6]>,
    von_mises: Vec<f64>,
) -> StaticResult {
    StaticResult {
        max_displacement: largest(&shape.nodes, displacement.iter().map(|d| d.length())),
        max_von_mises: largest(&shape.nodes, von_mises.iter().copied()),
        energy: 0.0,
        applied: DVec3::ZERO,
        reaction: DVec3::ZERO,
        reactions: Vec::new(),
        error: None,
        nodes: shape.nodes.clone(),
        skin: shape.skin.clone(),
        elements: shape.elements,
        displacement,
        von_mises,
        stress,
    }
}

/// Six numbers per node.
pub(super) fn tensors(flat: &[f64]) -> Vec<[f64; 6]> {
    let one = |s: &[f64]| std::array::from_fn(|i| s[i]);
    flat.chunks_exact(6).map(one).collect()
}
