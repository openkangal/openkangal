// SPDX-License-Identifier: AGPL-3.0-or-later
//! The heat flux of a slice from its temperatures.

use super::{SliceModel, P2};
use crate::HeatError;
use kangal_field::flat::Triangle;
use std::collections::BTreeMap;

/// The heat flux (mW/mm²) at the six nodes of each triangle with `temperature`
/// (K) at the nodes: the mean of the triangles of its body that meet there, so
/// the jump along a line between two bodies stays.
pub fn flux(model: &SliceModel, temperature: &[f64]) -> Result<Vec<[P2; 6]>, HeatError> {
    let mesh = model.mesh;
    mesh.check()
        .map_err(|fault| HeatError::BadValue(format!("the slice: {fault}; so it")))?;
    if temperature.len() != mesh.nodes.len() {
        return Err(HeatError::BadValue("the number of temperatures".into()));
    }
    if model.bodies.len() < mesh.body_count() {
        return Err(HeatError::BadReference("a material".into()));
    }
    let mut means: BTreeMap<(u32, u32), (P2, f64)> = BTreeMap::new();
    for (t, nodes) in mesh.triangles.iter().enumerate() {
        let shape = mesh.triangle(t);
        let body = mesh.bodies[t];
        let law = &model.bodies[body as usize].material.conductivity;
        for (k, node) in nodes.iter().enumerate() {
            let Some(p) = shape.at(Triangle::node(k)) else {
                return Err(HeatError::BadElement {
                    body: model.bodies[body as usize].name.clone(),
                    element: t,
                });
            };
            let own = nodes.iter().map(|n| temperature[*n as usize]);
            let slope = own
                .zip(p.gradient)
                .fold([0.0; 2], |s, (t, g)| [s[0] + t * g[0], s[1] + t * g[1]]);
            let k = law.tensor(temperature[*node as usize], [p.place[0], p.place[1], 0.0]);
            let (sum, count) = means.entry((body, *node)).or_default();
            for i in 0..2 {
                sum[i] -= k[i][0] * slope[0] + k[i][1] * slope[1];
            }
            *count += 1.0;
        }
    }
    let of = |(nodes, body): (&[u32; 6], &u32)| {
        nodes.map(|n| {
            let (sum, count) = means[&(*body, n)];
            sum.map(|q| q / count)
        })
    };
    Ok(mesh.triangles.iter().zip(&mesh.bodies).map(of).collect())
}

/// The estimated error of the flux as a part of it: how far the slopes within
/// the triangles are from the smooth `flux`, over the volume.
pub fn flux_error(model: &SliceModel, temperature: &[f64], flux: &[[P2; 6]]) -> f64 {
    let (mut off, mut all) = (0.0, 0.0);
    for ((t, nodes), smooth) in model.mesh.triangles.iter().enumerate().zip(flux) {
        let body = model.mesh.bodies[t] as usize;
        let law = &model.bodies[body].material.conductivity;
        for p in model.mesh.triangle(t).points().into_iter().flatten() {
            let sum = |of: &dyn Fn(usize) -> f64| -> f64 { (0..6).map(of).sum() };
            let own = |a: usize| temperature[nodes[a] as usize];
            let warm = sum(&|a| p.n[a] * own(a));
            let slope = [0, 1].map(|i| sum(&|a| p.gradient[a][i] * own(a)));
            let k = law.tensor(warm, [p.place[0], p.place[1], 0.0]);
            let volume = p.area * model.extent.depth(body, p.place[0]);
            for i in 0..2 {
                let even = sum(&|a| p.n[a] * smooth[a][i]);
                let raw = -(k[i][0] * slope[0] + k[i][1] * slope[1]);
                off += volume * (even - raw).powi(2);
                all += volume * even * even;
            }
        }
    }
    if off == 0.0 {
        0.0
    } else {
        (off / (all + off)).sqrt()
    }
}
