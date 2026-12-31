// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mean temperature of a body over its volume.

use crate::error::HeatError;
use crate::model::HeatBody;
use crate::vec3::{add, V3};
use kangal_field::tet::Tet;

#[derive(Clone, Debug, PartialEq)]
pub struct Mean {
    /// K.
    pub mean: f64,
    /// How it changes with the temperature and with the place of each node.
    pub by_temperature: Vec<f64>,
    pub by_place: Vec<V3>,
}

/// Of `temperature`, at the nodes of `body`.
pub fn mean(body: &HeatBody, temperature: &[f64]) -> Result<Mean, HeatError> {
    let mesh = &body.mesh;
    let block = &mesh.blocks[0];
    let count = mesh.nodes.len();
    if temperature.len() != count {
        return Err(HeatError::BadValue("the number of temperatures".into()));
    }
    let mut by_temperature = vec![0.0; count];
    // Of the volume, and of the temperature summed over it.
    let mut grown = vec![[[0.0; 3]; 2]; count];
    let (mut volume, mut sum) = (0.0, 0.0);
    for e in 0..block.len() {
        let (tet, conn) = (Tet::of(mesh, e), block.element(e));
        for (l, w) in tet.product_rule() {
            let p = tet.at(l).ok_or_else(|| HeatError::BadElement {
                body: body.name.clone(),
                element: e,
            })?;
            let own = conn.iter().zip(p.n);
            let t: f64 = own.map(|(i, n)| n * temperature[*i as usize]).sum();
            let dv = w * p.volume;
            volume += dv;
            sum += t * dv;
            for (a, i) in conn.iter().enumerate() {
                let i = *i as usize;
                by_temperature[i] += p.n[a] * dv;
                add(&mut grown[i][0], dv, p.gradient[a]);
                add(&mut grown[i][1], t * dv, p.gradient[a]);
            }
        }
    }
    let mean = sum / volume;
    if !(volume > 0.0 && mean.is_finite()) {
        return Err(HeatError::BadValue("the mean temperature".into()));
    }
    by_temperature.iter_mut().for_each(|v| *v /= volume);
    let by_place = grown
        .iter()
        .map(|[volumes, sums]| [0, 1, 2].map(|k| (sums[k] - mean * volumes[k]) / volume));
    Ok(Mean {
        mean,
        by_temperature,
        by_place: by_place.collect(),
    })
}
