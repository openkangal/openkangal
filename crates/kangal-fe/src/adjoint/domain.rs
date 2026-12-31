// SPDX-License-Identifier: AGPL-3.0-or-later
//! The terms of the volume: elastic, warming, forces on the mass.
//!
//! At a point whose nodes `a` carry `u_a` and `w_a`, with the gradients `g_a`
//! of the shape functions, `H_u = sum u_a g_aᵀ` and likewise `H_w`. Moving
//! node `a` changes the volume by `g_a`, and each gradient by
//! `d g_b = -g_a (g_b)_k` for a movement along `k`, so of `sigma(u) : H_w dV`
//! there comes `((sigma_u : H_w) g_a - (sigma_u H_w + sigma_w H_u)ᵀ g_a) dV`.
//!
//! Where an element shares its change of volume `t` (`volume.rs`) the stresses
//! have that of the element, and to `sigma_u : H_w` comes the mean stress of `w`
//! times what the change of volume of `u` at the point is above that of the
//! element.

use super::acting::warm_at;
use super::round::both;
use super::{State, Terms};
use crate::assembly::poll;
use crate::conditions::fitted::{corner_weights, even};
use crate::conditions::quadrature::VolumeRule;
use crate::conditions::thermal::rise_shares;
use crate::conditions::vector::{add as plus, dot, scale, M3, V3};
use crate::conditions::{tets, ConditionError};
use crate::volume::Shared;
use kangal_field::Mesh;

/// `sum v_a g_aᵀ` over the nodes of an element.
pub(super) fn gradient(conn: &[u32], v: &[f64], g: &[V3]) -> M3 {
    let mut out = [[0.0; 3]; 3];
    for (&n, g) in conn.iter().zip(g) {
        for (i, row) in out.iter_mut().enumerate() {
            *row = plus(*row, scale(*g, v[3 * n as usize + i]));
        }
    }
    out
}

pub(super) fn trace(m: &M3) -> f64 {
    m[0][0] + m[1][1] + m[2][2]
}

/// Gives a displacement gradient the change of volume `growth`.
pub(super) fn grow(h: &mut M3, growth: f64) {
    let lacking = (growth - trace(h)) / 3.0;
    (0..3).for_each(|i| h[i][i] += lacking);
}

/// The stress of the displacement gradient `h`.
pub(super) fn stress(elastic: &[[f64; 6]; 6], h: &M3) -> M3 {
    let strain = [
        h[0][0],
        h[1][1],
        h[2][2],
        h[1][2] + h[2][1],
        h[0][2] + h[2][0],
        h[0][1] + h[1][0],
    ];
    let s = elastic.map(|row| -> f64 { row.iter().zip(strain).map(|(d, e)| d * e).sum() });
    [[s[0], s[5], s[4]], [s[5], s[1], s[3]], [s[4], s[3], s[2]]]
}

/// `vᵀ (a b)`.
pub(super) fn through(v: V3, a: &M3, b: &M3) -> V3 {
    let va = [0, 1, 2].map(|k| (0..3).map(|j| v[j] * a[j][k]).sum::<f64>());
    [0, 1, 2].map(|k| (0..3).map(|j| va[j] * b[j][k]).sum())
}

pub(super) fn add(
    state: &State,
    w: &[f64],
    terms: Terms,
    out: &mut [V3],
    stopped: &dyn Fn() -> bool,
) -> Result<(), ConditionError> {
    let block = tets(state.mesh)?;
    let field = state.acting.body;
    if terms == Terms::Balance {
        add_inner(state, w, out, stopped)?;
    }
    if field.is_none() {
        return Ok(());
    }
    let rule = VolumeRule::new(state.mesh);
    for e in 0..block.len() {
        poll(e, stopped)?;
        let conn = block.element(e);
        rule.visit(state.mesh, e, |p| {
            let mut own = [0.0; 3];
            for (&n, v) in conn.iter().zip(p.n) {
                let at = 3 * n as usize;
                own = plus(own, scale([w[at], w[at + 1], w[at + 2]], v));
            }
            let work = dot(own, field.value(p.x));
            let along = field.along(own);
            for ((&n, g), v) in conn.iter().zip(p.gradient).zip(p.n) {
                let slope = plus(scale(g, work), scale(along, v));
                let to = &mut out[n as usize];
                *to = plus(*to, scale(slope, p.dv));
            }
        })?;
    }
    Ok(())
}

/// The elastic term and the warming, at the points the solution sums them.
fn add_inner(
    state: &State,
    w: &[f64],
    out: &mut [V3],
    stopped: &dyn Fn() -> bool,
) -> Result<(), ConditionError> {
    let block = tets(state.mesh)?;
    let rule = VolumeRule::of_stiffness(state.mesh);
    for e in 0..block.len() {
        poll(e, stopped)?;
        let conn = block.element(e);
        let mut warm = state.acting.warming.of(state.mesh, e);
        let elastic = state.elastic_of(e);
        let shared = Shared::of(block.ty, &state.mesh.nodes, conn, elastic);
        // What the turning of its axes does.
        let mut turning = 0.0;
        let growth = shared.map(|s| [s.growth(conn, state.displacement), s.growth(conn, w)]);
        if growth.is_some() {
            warm = even(warm[..4].iter().sum::<f64>() / 4.0);
        }
        rule.visit(state.mesh, e, |p| {
            let hu = gradient(conn, state.displacement, &p.gradient);
            let hw = gradient(conn, w, &p.gradient);
            let (mut eu, mut ew) = (hu, hw);
            if let Some([u, w]) = growth {
                grow(&mut eu, u);
                grow(&mut ew, w);
            }
            let mut su = stress(elastic, &eu);
            let warm = warm_at(&warm, block.ty, p);
            state.acting.warming.taken_from(&mut su, warm);
            let sw = stress(elastic, &ew);
            if let Some(round) = state.round {
                turning += p.dv * both(&round.turned(e, &hu), &hw);
            }
            let mut energy: f64 = su.iter().zip(&hw).map(|(s, h)| dot(*s, *h)).sum();
            if let Some([u, _]) = growth {
                energy += trace(&sw) / 3.0 * (trace(&hu) - u);
            }
            for (&n, g) in conn.iter().zip(p.gradient) {
                let turned = plus(through(g, &su, &hw), through(g, &sw, &hu));
                let to = &mut out[n as usize];
                *to = plus(*to, scale(plus(scale(g, -energy), turned), p.dv));
            }
        })?;
        if let Some(round) = state.round {
            let by = scale(round.by_corner(&state.mesh.nodes, conn), -turning);
            for &n in &conn[..4] {
                let to = &mut out[n as usize];
                *to = plus(*to, by);
            }
        }
    }
    Ok(())
}

/// How [`Terms::Balance`] changes with the warming at each node, mm³ for each
/// MPa of [`Warming::at_nodes`](super::Warming): the work of its forces on
/// `w`. The von Mises stress does not follow it, displacements held.
pub fn by_warming(
    state: &State,
    w: &[f64],
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<f64>, ConditionError> {
    state.check(w)?;
    let block = tets(state.mesh)?;
    let rule = VolumeRule::of_stiffness(state.mesh);
    let mut out = vec![0.0; state.mesh.nodes.len()];
    for e in 0..block.len() {
        poll(e, stopped)?;
        let conn = block.element(e);
        let shared = Shared::of(block.ty, &state.mesh.nodes, conn, state.elastic_of(e)).is_some();
        rule.visit(state.mesh, e, |p| {
            let grown = trace(&gradient(conn, w, &p.gradient)) * p.dv;
            // An element with one change of volume has one warming.
            let at = match shared {
                true => std::array::from_fn(|c| if c < 4 { 0.25 } else { 0.0 }),
                false => corner_weights(block.ty, &p.n),
            };
            let shares = rise_shares(block.ty, at);
            for (&n, share) in conn.iter().zip(shares) {
                out[n as usize] += grown * share;
            }
        })?;
    }
    Ok(out)
}

/// The forces at the nodes that go with the displacements `v`, `K v`, for a
/// material that takes `elastic` stress for a unit strain.
pub fn forces_of(
    mesh: &Mesh,
    elastic: &[[f64; 6]; 6],
    v: &[f64],
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<f64>, ConditionError> {
    let expected = 3 * mesh.nodes.len();
    if v.len() != expected {
        let got = v.len();
        return Err(ConditionError::WrongLength { expected, got });
    }
    let block = tets(mesh)?;
    let rule = VolumeRule::of_stiffness(mesh);
    let mut out = vec![0.0; expected];
    for e in 0..block.len() {
        poll(e, stopped)?;
        let conn = block.element(e);
        let shared = Shared::of(block.ty, &mesh.nodes, conn, elastic);
        let growth = shared.map(|s| s.growth(conn, v));
        rule.visit(mesh, e, |p| {
            let mut h = gradient(conn, v, &p.gradient);
            // With one mean stress over the element its own gradients sum to
            // the shared ones.
            if let Some(growth) = growth {
                grow(&mut h, growth);
            }
            let s = stress(elastic, &h);
            for (&n, g) in conn.iter().zip(p.gradient) {
                for (k, row) in s.iter().enumerate() {
                    out[3 * n as usize + k] += p.dv * dot(*row, g);
                }
            }
        })?;
    }
    Ok(out)
}
