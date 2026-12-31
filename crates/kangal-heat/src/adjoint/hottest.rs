// SPDX-License-Identifier: AGPL-3.0-or-later
//! The highest temperature as a smooth number: the hottest place jumps, a
//! mean that weighs the hot parts most does not.

use crate::error::HeatError;
use crate::model::HeatBody;
use crate::vec3::{add, V3};
use kangal_field::tet::Tet;

/// As that of the largest stress (`kangal_fe::adjoint`).
const POWER: i32 = 24;

#[derive(Clone, Debug, PartialEq)]
pub struct Hottest {
    /// K.
    pub highest: f64,
    /// `∫ r^(p+1) / ∫ r^p` of the part `r` of the way from the coldest to the
    /// highest: 1 when the mean is the highest.
    pub part: f64,
    /// How the highest changes with the temperature and with the place of
    /// each node: the change of the mean over `part`, the coldest held.
    pub by_temperature: Vec<f64>,
    pub by_place: Vec<V3>,
}

/// Follows the highest of `temperature`, at the nodes of `body`.
pub fn hottest(body: &HeatBody, temperature: &[f64]) -> Result<Hottest, HeatError> {
    let mesh = &body.mesh;
    let block = &mesh.blocks[0];
    if temperature.len() != mesh.nodes.len() {
        return Err(HeatError::BadValue("the number of temperatures".into()));
    }
    let lowest = temperature.iter().copied().fold(f64::MAX, f64::min);
    let highest = temperature.iter().copied().fold(f64::MIN, f64::max);
    let span = highest - lowest;
    let mut out = Hottest {
        highest,
        part: 1.0,
        by_temperature: vec![0.0; temperature.len()],
        by_place: vec![[0.0; 3]; temperature.len()],
    };
    if !(span > 0.0 && span.is_finite()) {
        return Err(HeatError::BadValue(
            "a temperature that is the same everywhere".into(),
        ));
    }
    let each = |visit: &mut dyn FnMut(f64, f64, &[u32], &[f64; 10], &[V3; 10])| {
        for e in 0..block.len() {
            let (tet, conn) = (Tet::of(mesh, e), block.element(e));
            for (l, w) in tet.product_rule() {
                let p = tet.at(l).ok_or_else(|| HeatError::BadElement {
                    body: body.name.clone(),
                    element: e,
                })?;
                let own = conn.iter().zip(p.n);
                let t: f64 = own.map(|(i, n)| n * temperature[*i as usize]).sum();
                // A parabola can pass below its nodes.
                let r = ((t - lowest) / span).max(0.0);
                visit(r, w * p.volume, conn, &p.n, &p.gradient);
            }
        }
        Ok::<(), HeatError>(())
    };
    let (mut below, mut above) = (0.0, 0.0);
    each(&mut |r, dv, _, _, _| {
        below += r.powi(POWER) * dv;
        above += r.powi(POWER + 1) * dv;
    })?;
    let mean = above / below;
    if !(mean > 0.0 && mean.is_finite()) {
        return Err(HeatError::BadValue("the highest temperature".into()));
    }
    let power = f64::from(POWER);
    each(&mut |r, dv, conn, n, g| {
        let by = (power + 1.0) * r.powi(POWER) - mean * power * r.powi(POWER - 1);
        let grown = r.powi(POWER) * (r - mean);
        for (a, i) in conn.iter().enumerate() {
            let i = *i as usize;
            out.by_temperature[i] += by * n[a] * dv / (below * mean);
            add(
                &mut out.by_place[i],
                span * grown * dv / (below * mean),
                g[a],
            );
        }
    })?;
    out.part = mean;
    Ok(out)
}
