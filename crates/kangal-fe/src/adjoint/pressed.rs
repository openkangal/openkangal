// SPDX-License-Identifier: AGPL-3.0-or-later
//! The load factor at which a part buckles. With the stress `s` of the loads at
//! the displacements `u` and the shape `v` it gives way in,
//! `v·K v + factor v·G(s) v = 0`, so
//!
//!     d factor = factor (v·dK v + factor v·dG v) / (v·K v)
//!
//! `v·G v = ∫ s : Q dV` with `Q = Hᵀ H` of the gradients `H` of `v`. It
//! follows the displacements too: what it changes with them has an adjoint of
//! its own. R. T. Haftka, Z. Gürdal, "Elements of Structural Optimization"
//! (Kluwer, 1992), chapter 7.

use super::acting::warm_at;
use super::domain::{gradient, grow, stress, through, trace};
use super::{by_place, forces_of, Acting, State, Terms};
use crate::assembly::poll;
use crate::conditions::fitted::even;
use crate::conditions::quadrature::VolumeRule;
use crate::conditions::vector::{add, dot, scale, M3, V3};
use crate::conditions::{tets, ConditionError};
use crate::volume::Shared;

/// What a load factor changes with, but for what goes through the displacements.
#[derive(Clone, Debug, PartialEq)]
pub struct PressedShape {
    /// With each displacement, three per node.
    pub by_motion: Vec<f64>,
    /// With the place of each node, displacements held.
    pub by_place: Vec<[f64; 3]>,
}

/// `Hᵀ H`.
fn squared(h: &M3) -> M3 {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| h[k][i] * h[k][j]).sum::<f64>()))
}

/// Of `factor` with the shape `v`, three per node, of the part in `state`
/// under the loads at factor 1.
pub fn load_factor(
    state: &State,
    factor: f64,
    v: &[f64],
    stopped: &dyn Fn() -> bool,
) -> Result<PressedShape, ConditionError> {
    state.check(v)?;
    if state.round.is_some() || state.acting.warming.by_axes != [0.0; 6] {
        return Err(ConditionError::BadValue("a material with axes of its own"));
    }
    let stiff: f64 = forces_of(state.mesh, state.elastic, v, stopped)?
        .iter()
        .zip(v)
        .map(|(f, v)| f * v)
        .sum();
    if !(stiff > 0.0 && stiff.is_finite() && factor.is_finite()) {
        return Err(ConditionError::BadValue("the shape it buckles in"));
    }
    let nothing = Acting::default();
    let alone = State {
        acting: &nothing,
        displacement: v,
        ..*state
    };
    let (first, second) = (factor / stiff, factor * factor / stiff);
    // The balance has `-K v`.
    let mut places = by_place(&alone, v, Terms::Balance, stopped)?;
    places.iter_mut().for_each(|p| *p = scale(*p, -first));
    let mut motions = vec![0.0; v.len()];
    let block = tets(state.mesh)?;
    let rule = VolumeRule::of_stiffness(state.mesh);
    for e in 0..block.len() {
        poll(e, stopped)?;
        let conn = block.element(e);
        let mut warm = state.acting.warming.of(state.mesh, e);
        let shared = Shared::of(block.ty, &state.mesh.nodes, conn, state.elastic);
        // The change of volume of the element, and the mean of `tr Q` in it.
        let mut means = None;
        if let Some(shared) = shared {
            warm = even(warm[..4].iter().sum::<f64>() / 4.0);
            let (mut sum, mut volume) = (0.0, 0.0);
            rule.visit(state.mesh, e, |p| {
                sum += p.dv * trace(&squared(&gradient(conn, v, &p.gradient)));
                volume += p.dv;
            })?;
            means = Some([shared.growth(conn, state.displacement), sum / volume]);
        }
        rule.visit(state.mesh, e, |p| {
            let hu = gradient(conn, state.displacement, &p.gradient);
            let hv = gradient(conn, v, &p.gradient);
            let q = squared(&hv);
            let (mut eu, mut eq) = (hu, q);
            if let Some([growth, mean]) = means {
                grow(&mut eu, growth);
                grow(&mut eq, mean);
            }
            let mut s = stress(state.elastic, &eu);
            let warm = warm_at(&warm, block.ty, p);
            (0..3).for_each(|i| s[i][i] -= warm);
            let dq = stress(state.elastic, &eq);
            let mut work: f64 = s.iter().zip(&q).map(|(s, q)| dot(*s, *q)).sum();
            if let Some([growth, _]) = means {
                work += trace(&dq) / 3.0 * (trace(&hu) - growth);
            }
            for (&n, g) in conn.iter().zip(p.gradient) {
                let turned: V3 = add(through(g, &dq, &hu), scale(through(g, &s, &q), 2.0));
                let own = add(scale(g, work), scale(turned, -1.0));
                let to = &mut places[n as usize];
                *to = add(*to, scale(own, second * p.dv));
                for (k, row) in dq.iter().enumerate() {
                    motions[3 * n as usize + k] += second * p.dv * dot(*row, g);
                }
            }
        })?;
    }
    Ok(PressedShape {
        by_motion: motions,
        by_place: places,
    })
}
