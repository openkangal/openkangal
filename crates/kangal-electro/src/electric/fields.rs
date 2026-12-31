// SPDX-License-Identifier: AGPL-3.0-or-later
//! The field in the elements, from the slope of the potential.

use super::equations::Equations;
use crate::EPSILON_0;
use kangal_field::vec3::{add, dot, V3};
use kangal_field::Bary;

/// The field at a point of element `t`, V/mm.
pub(super) fn field_at(equations: &Equations, t: usize, potential: &[f64], l: &Bary) -> V3 {
    let mut out = [0.0; 3];
    if let Some(p) = equations.element(t).at(l) {
        let (own, count) = equations.of_tet(t);
        for i in 0..count {
            add(&mut out, -potential[own[i]], p.gradient[i]);
        }
    }
    out
}

/// In the middle and at the corners of every element.
pub(super) fn element_fields(equations: &Equations, potential: &[f64]) -> (Vec<V3>, Vec<[V3; 4]>) {
    let corner = |k: usize| std::array::from_fn(|i| f64::from(u8::from(i == k)));
    (0..equations.model.mesh.tets.len())
        .map(|t| {
            if !equations.is_filled(t) {
                return ([0.0; 3], [[0.0; 3]; 4]);
            }
            let at = |l: Bary| field_at(equations, t, potential, &l);
            (at([0.25; 4]), std::array::from_fn(|k| at(corner(k))))
        })
        .unzip()
}

/// The energy in each region, J.
pub(super) fn energies(equations: &Equations, potential: &[f64]) -> Vec<f64> {
    let model = equations.model;
    let mut out = vec![0.0; model.permittivity.len()];
    for t in (0..model.mesh.tets.len()).filter(|t| equations.is_filled(*t)) {
        let region = model.mesh.region[t] as usize;
        let tet = equations.element(t);
        for (l, w) in tet.conduction_rule() {
            let e = field_at(equations, t, potential, l);
            let d = model.permittivity[region].times(e);
            out[region] += 0.5 * EPSILON_0 * w * model.mesh.volume(t) * dot(e, d);
        }
    }
    out
}
