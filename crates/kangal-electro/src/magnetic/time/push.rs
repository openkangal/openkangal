// SPDX-License-Identifier: AGPL-3.0-or-later
//! The force on the body that moves.
//!
//! The virtual work of a layer of elements tells the push on all it goes
//! around. Right beside a magnet that layer lies in the magnet's own strong
//! field, and a coarse mesh lets the magnet push itself there. So for a magnet
//! the layer lies at whatever stands still and is magnetic, and at the ends of
//! the room; what the still currents inside of it feel is taken off again.

use super::{Stretch, TimedModel};
use crate::electric::BodyForce;
use crate::magnetic::equations::Equations;
use crate::magnetic::fields::{force_by, force_on};
use crate::magnetic::laws::Law;
use crate::magnetic::potential::gradients;
use crate::magnetic::{MagneticMaterial, Remanence};
use crate::{ElectroError, ROUND};
use kangal_field::edge::EdgeOrder;
use kangal_field::vec3::{add, cross, dot, V3};

/// A permeability this near to that of empty space feels nothing.
const EMPTY: f64 = 1e-3;

fn is_magnetic(m: &MagneticMaterial) -> bool {
    let is_empty = matches!(m.law, Law::Straight(p) if (p - 1.0).abs() < EMPTY);
    !is_empty || m.remanence != Remanence::None
}

/// N along its way. `a`: the potential, `pace`: its `dA/dt`, both at every
/// unknown; `currents`: in one turn of each coil.
pub(super) fn push(
    model: &TimedModel,
    stretch: &Stretch,
    equations: &Equations,
    a: &[f64],
    pace: &[f64],
    currents: &[f64],
) -> Result<f64, ElectroError> {
    let materials = &equations.model.materials;
    let has_magnet = (0u32..)
        .zip(materials)
        .any(|(r, m)| stretch.is_own(r) && m.remanence != Remanence::None);
    if !has_magnet {
        let all = force_on(equations, a, &|r| stretch.is_own(r))?;
        return Ok(dot(all.force, stretch.direction()));
    }
    let share = inside(stretch, equations);
    let mut all = force_by(equations, a, &share)?;
    for (t, j) in still_currents(model, stretch, equations, pace, currents)? {
        take_off(equations, a, &share, (t, j), &mut all)?;
    }
    Ok(dot(all.force, stretch.direction()))
}

/// 0 at the nodes of what is still and magnetic and of the flat sides the body
/// moves against, else 1.
fn inside(stretch: &Stretch, equations: &Equations) -> Vec<f64> {
    let mesh = equations.model.mesh;
    let materials = &equations.model.materials;
    let mut out = mesh.nodes_of(|t| {
        let r = mesh.region[t];
        !stretch.is_own(r) && is_magnetic(&materials[r as usize])
    });
    for f in mesh.outer.iter().filter(|f| f.side != ROUND) {
        if stretch.direction()[usize::from(f.side) / 2].abs() > 1e-9 {
            f.nodes.iter().for_each(|v| out[*v as usize] = true);
        }
    }
    out.iter().map(|o| f64::from(u8::from(!*o))).collect()
}

/// A/mm² at the points of the rule of [`take_off`], in all that stands still.
fn still_currents(
    model: &TimedModel,
    stretch: &Stretch,
    equations: &Equations,
    pace: &[f64],
    currents: &[f64],
) -> Result<Vec<(usize, Vec<V3>)>, ElectroError> {
    let mesh = equations.model.mesh;
    let is_second = equations.space.order != EdgeOrder::First;
    let is_still = |t: usize| !stretch.is_own(mesh.region[t]);
    let mut out = Vec::new();
    for t in (0..mesh.tets.len()).filter(|t| is_still(*t)) {
        let conductivity = model.conductivity[mesh.region[t] as usize];
        if conductivity == 0.0 {
            continue;
        }
        let (g, _) = gradients(mesh, t)?;
        let own = equations.space.of_tet(t);
        let at = |l| {
            let value = equations.functions(t, &g, l).value;
            let mut j = [0.0; 3];
            for (i, n) in own.iter().zip(&value).take(equations.space.order.count()) {
                add(&mut j, -conductivity * pace[*i], *n);
            }
            j
        };
        let rule = mesh.element(t, is_second).product_rule();
        out.push((t, rule.iter().map(|(l, _)| at(l)).collect()));
    }
    for (coil, current) in model.coils.iter().zip(currents) {
        for (t, density) in &coil.density {
            let t = *t as usize;
            if is_still(t) {
                let count = mesh.element(t, is_second).product_rule().len();
                let j = density.map(|d| d * coil.turns * current);
                out.push((t, vec![j; count]));
            }
        }
    }
    Ok(out)
}

/// Takes `∫ g J × B` of one element off.
fn take_off(
    equations: &Equations,
    a: &[f64],
    share: &[f64],
    (t, currents): (usize, Vec<V3>),
    all: &mut BodyForce,
) -> Result<(), ElectroError> {
    let mesh = equations.model.mesh;
    let (g, volume) = gradients(mesh, t)?;
    let own = mesh.tets[t].map(|v| share[v as usize]);
    let is_second = equations.space.order != EdgeOrder::First;
    let tet = mesh.element(t, is_second);
    for ((l, w), j) in tet.product_rule().iter().zip(currents) {
        let part: f64 = own.iter().zip(l).map(|(s, l)| s * l).sum();
        let push = cross(j, equations.flux_at(t, &g, l, a));
        all.push(push.map(|p| -part * w * volume * p), tet.place(l));
    }
    Ok(())
}
