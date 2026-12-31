// SPDX-License-Identifier: AGPL-3.0-or-later
//! The frequency of a mode. With the shape `v` of modal mass 1 and
//! `omega² = v·K v` there is no adjoint to solve for: `v` is its own, and
//! `d omega² = v·(dK - omega² dM) v`.
//!
//! Of modes at one frequency none has a change of its own: a small change
//! picks new ones among their mixtures. Their mean has one.

use super::{by_place, Acting, State, Terms};
use crate::assembly::poll;
use crate::conditions::quadrature::VolumeRule;
use crate::conditions::vector::{add, dot, scale, V3};
use crate::conditions::{tets, ConditionError};
use crate::Vibration;
use kangal_field::Mesh;
use std::f64::consts::TAU;

/// The mean frequency of `modes`, Hz, and how it changes with the place of
/// each node. `density` is in the unit [`crate::modes`] had.
pub fn frequency(
    mesh: &Mesh,
    elastic: &[[f64; 6]; 6],
    density: f64,
    modes: &[Vibration],
    stopped: &dyn Fn() -> bool,
) -> Result<(f64, Vec<[f64; 3]>), ConditionError> {
    let block = tets(mesh)?;
    let mean = modes.iter().map(|m| m.omega2).sum::<f64>() / modes.len().max(1) as f64;
    if !(mean > 0.0 && mean.is_finite()) {
        return Err(ConditionError::BadValue("the frequency"));
    }
    let hertz = mean.sqrt() / TAU;
    let nothing = Acting::default();
    let rule = VolumeRule::of_mass(mesh);
    let mut out: Vec<V3> = vec![[0.0; 3]; mesh.nodes.len()];
    for m in modes {
        let state = State {
            mesh,
            elastic,
            round: None,
            acting: &nothing,
            displacement: &m.shape,
        };
        // The balance has `-K u`.
        let stiff = by_place(&state, &m.shape, Terms::Balance, stopped)?;
        for (sum, own) in out.iter_mut().zip(stiff) {
            *sum = add(*sum, scale(own, -1.0));
        }
        for e in 0..block.len() {
            poll(e, stopped)?;
            let conn = block.element(e);
            rule.visit(mesh, e, |p| {
                let mut own = [0.0; 3];
                for (&n, v) in conn.iter().zip(p.n) {
                    let at = 3 * n as usize;
                    own = add(
                        own,
                        scale([m.shape[at], m.shape[at + 1], m.shape[at + 2]], v),
                    );
                }
                let moving = m.omega2 * density * dot(own, own) * p.dv;
                for (&n, g) in conn.iter().zip(p.gradient) {
                    let to = &mut out[n as usize];
                    *to = add(*to, scale(g, -moving));
                }
            })?;
        }
    }
    let by = 1.0 / (2.0 * TAU * TAU * hertz * modes.len() as f64);
    out.iter_mut().for_each(|v| *v = scale(*v, by));
    Ok((hertz, out))
}
