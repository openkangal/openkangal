// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stresses a part has before anything loads it, brought to the mesh of
//! another case and added to what its loads do
//! (docs/design/additive.md, "Into other cases").

use crate::{AnalysisError, Extreme, Meshed, StaticResult};
use glam::DVec3;
use kangal_field::{FieldKind, FieldLocation, FieldMap, MapOptions};
use std::sync::Arc;

/// How far outside the other mesh a node may lie, in sizes of its elements.
const REACH: f64 = 0.5;

/// `stress` (MPa: xx, yy, zz, yz, xz, xy) at the nodes of all meshes of
/// `from`, one after the other, read at the nodes of those of `to`.
pub fn residual_on(
    from: &[&Meshed],
    stress: &[[f64; 6]],
    to: &[&Meshed],
) -> Result<Vec<[f64; 6]>, AnalysisError> {
    let nodes: usize = from.iter().map(|m| m.nodes()).sum();
    if from.len() != to.len() || stress.len() != nodes {
        return Err(AnalysisError::BadInput("the residual stresses"));
    }
    let mut out = Vec::new();
    let mut rest = stress;
    for (from, to) in from.iter().zip(to) {
        let (own, others) = rest.split_at(from.nodes());
        rest = others;
        if Arc::ptr_eq(&from.mesh, &to.mesh) {
            out.extend_from_slice(own);
            continue;
        }
        let refused = |e: kangal_field::MapError| {
            AnalysisError::Condition(format!(
                "the residual stresses do not fit the mesh of this study: {e}"
            ))
        };
        let size = (from.volume() / from.elements().max(1) as f64).cbrt();
        let node = FieldLocation::Node;
        let options = MapOptions::new(REACH * size);
        let map = FieldMap::new(&from.mesh, node, &to.mesh, node, &options).map_err(refused)?;
        let mapped = map.apply(FieldKind::Tensor, own.as_flattened());
        let mapped = mapped.and_then(|m| m.complete()).map_err(refused)?;
        out.extend(mapped.chunks_exact(6).map(|s| {
            let s: [f64; 6] = std::array::from_fn(|i| s[i]);
            s
        }));
    }
    Ok(out)
}

/// The stress of von Mises of `xx, yy, zz, yz, xz, xy`.
fn von_mises(s: &[f64; 6]) -> f64 {
    let normal = (s[0] - s[1]).powi(2) + (s[1] - s[2]).powi(2) + (s[2] - s[0]).powi(2);
    let shear = s[3] * s[3] + s[4] * s[4] + s[5] * s[5];
    (0.5 * normal + 3.0 * shear).sqrt()
}

impl StaticResult {
    /// Adds stresses that were in the part before. They balance each other,
    /// so an elastic part moves under its loads as it would without them:
    /// its displacements and reactions stay.
    pub fn add_residual(&mut self, residual: &[[f64; 6]]) {
        for (sum, more) in self.stress.iter_mut().zip(residual) {
            for (sum, more) in sum.iter_mut().zip(more) {
                *sum += more;
            }
        }
        self.von_mises = self.stress.iter().map(von_mises).collect();
        let most = (0..self.von_mises.len())
            .max_by(|a, b| self.von_mises[*a].total_cmp(&self.von_mises[*b]));
        if let Some(n) = most {
            self.max_von_mises = Extreme {
                value: self.von_mises[n],
                at: self.nodes.get(n).copied().unwrap_or(DVec3::ZERO),
            };
        }
    }
}
