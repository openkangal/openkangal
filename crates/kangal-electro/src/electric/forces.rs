// SPDX-License-Identifier: AGPL-3.0-or-later
//! Forces on the bodies, from the stresses of the field around them.
//!
//! A body is moved a little while the field is held: only the layer of
//! elements around it deforms, and the work the stresses `ε (E E - E²/2)` do
//! there is that of the force (the virtual work of Coulomb 1983, "A
//! methodology for the determination of global electromechanical quantities
//! from a finite element analysis"). With the function `g` that is 1 on the
//! body and 0 at all other nodes, `F = -∫ T grad g`. What touches the body
//! counts as what is around it.
//!
//! Where the body reaches the outside of the room, a mirror say, `g` is not 0
//! there, and the layer is pulled at the outside too. That is no force on the
//! body: `F = -∫ T grad g + ∫ g T n` over the outside of the layer. Without it
//! a body cut by two mirrors is pushed along by as much as the elements at the
//! two differ.

use super::equations::Equations;
use super::fields::field_at;
use super::result::BodyForce;
use crate::EPSILON_0;
use kangal_field::edge::FlatTriangle;
use kangal_field::tet::TRIANGLE;
use kangal_field::vec3::{add, dot, V3};
use kangal_field::{Bary, TET_FACES};
use std::collections::HashSet;

/// The stress of the field at a point of element `t`, times `v`, J/mm³.
fn stress(equations: &Equations, t: usize, potential: &[f64], l: &Bary, v: V3) -> V3 {
    let e = field_at(equations, t, potential, l);
    let region = equations.model.mesh.region[t] as usize;
    let d = equations.model.permittivity[region]
        .times(e)
        .map(|d| EPSILON_0 * d);
    let mut out = [0.0; 3];
    add(&mut out, dot(d, v), e);
    add(&mut out, -0.5 * dot(e, d), v);
    out
}

fn sorted(mut face: [u32; 3]) -> [u32; 3] {
    face.sort_unstable();
    face
}

/// What the outside pulls at the faces element `t` has there, taken off again.
fn at_the_outside(
    equations: &Equations,
    potential: &[f64],
    t: usize,
    (on, outer): (&[bool], &HashSet<[u32; 3]>),
    out: &mut BodyForce,
) {
    let mesh = equations.model.mesh;
    let corners = mesh.tets[t];
    let tet = equations.element(t);
    for face in TET_FACES {
        let nodes = face.map(|k| corners[k]);
        let touches = nodes.iter().any(|v| on[*v as usize]);
        if !touches || !outer.contains(&sorted(nodes)) {
            continue;
        }
        let Some(flat) = FlatTriangle::of(nodes.map(|v| mesh.nodes[v as usize])) else {
            continue;
        };
        for (l, w) in TRIANGLE {
            let mut place = [0.0; 4];
            let mut g = 0.0;
            for ((k, v), l) in face.into_iter().zip(nodes).zip(l) {
                place[k] = l;
                if on[v as usize] {
                    g += l;
                }
            }
            let pull = stress(equations, t, potential, &place, flat.normal);
            out.push(pull.map(|p| w * flat.area * g * p), tet.place(&place));
        }
    }
}

/// Of each region, that of the room left at 0.
pub(super) fn forces(equations: &Equations, potential: &[f64]) -> Vec<BodyForce> {
    let model = equations.model;
    let mesh = model.mesh;
    let regions = model.permittivity.len();
    let mut out = vec![BodyForce::default(); regions];
    let outer: HashSet<_> = mesh.outer.iter().map(|f| sorted(f.nodes)).collect();
    for (r, out) in out.iter_mut().enumerate().skip(1) {
        let on = mesh.nodes_of(|t| mesh.region[t] as usize == r);
        for (t, corners) in mesh.tets.iter().enumerate() {
            let region = mesh.region[t] as usize;
            let touches = corners.iter().any(|v| on[*v as usize]);
            if region == r || !touches || !equations.is_filled(t) {
                continue;
            }
            let tet = equations.element(t);
            let Some((gradient, volume)) = tet.corner_gradients(&[0.25; 4]) else {
                continue;
            };
            let mut slope = [0.0; 3];
            for (v, g) in corners.iter().zip(gradient) {
                if on[*v as usize] {
                    add(&mut slope, 1.0, g);
                }
            }
            for (l, w) in tet.conduction_rule() {
                let work = stress(equations, t, potential, l, slope);
                out.push(work.map(|s| -w * volume * s), tet.place(l));
            }
            at_the_outside(equations, potential, t, (&on[..], &outer), out);
        }
    }
    out
}
