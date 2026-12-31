// SPDX-License-Identifier: AGPL-3.0-or-later
//! Temperatures of a heat computation as the strain the bodies of a static
//! case want to take, also when that has other meshes
//! (docs/design/heat.md, "Thermal stress").

use crate::{AnalysisError, Between, Meshed};
use kangal_field::{FieldKind, FieldLocation, FieldMap, MapOptions};
use std::sync::Arc;

/// How far outside the other mesh a node may lie, in sizes of its elements:
/// both follow the same faces, each with its own corners.
const REACH: f64 = 0.5;

/// The free strain at the nodes of each mesh of `to`, for
/// [`crate::structure::Load::Warmed`]. `temperature` holds K at the nodes of
/// all the meshes of `from`, one after the other, as results give it; the
/// two meshes of a body may differ. `strain` tells the free strain of a body
/// at a temperature in K, or in words why it is not known. `between` says how
/// the temperatures run between the nodes.
pub fn warming(
    from: &[&Meshed],
    temperature: &[f64],
    to: &[&Meshed],
    strain: &dyn Fn(usize, f64) -> Result<f64, String>,
    between: Between,
) -> Result<Vec<Vec<f64>>, AnalysisError> {
    let nodes: usize = from.iter().map(|m| m.nodes()).sum();
    if from.len() != to.len() || temperature.len() != nodes {
        return Err(AnalysisError::BadInput("the temperatures"));
    }
    let mut out = Vec::with_capacity(to.len());
    let mut rest = temperature;
    for (b, (from, to)) in from.iter().zip(to).enumerate() {
        let (own, others) = rest.split_at(from.nodes());
        rest = others;
        let own = on_mesh(from, own, to, between)?;
        let strained: Result<Vec<f64>, String> = own.iter().map(|t| strain(b, *t)).collect();
        out.push(strained.map_err(AnalysisError::Condition)?);
    }
    Ok(out)
}

/// The `values` at the nodes of `from`, read at those of `to`.
pub(crate) fn on_mesh(
    from: &Meshed,
    values: &[f64],
    to: &Meshed,
    between: Between,
) -> Result<Vec<f64>, AnalysisError> {
    if Arc::ptr_eq(&from.mesh, &to.mesh) {
        return Ok(values.to_vec());
    }
    let refused = |e: kangal_field::MapError| {
        AnalysisError::Condition(format!(
            "the temperatures do not fit the mesh of the static case: {e}"
        ))
    };
    let size = (from.volume() / from.elements().max(1) as f64).cbrt();
    let node = FieldLocation::Node;
    let options = MapOptions::new(REACH * size);
    let read = between.read(from);
    let map = FieldMap::new(&read.mesh(), node, &to.mesh, node, &options).map_err(refused)?;
    let mapped = map.apply(FieldKind::Scalar, &read.values(values));
    let mapped = mapped.map_err(refused)?;
    mapped.complete().map_err(refused)
}
