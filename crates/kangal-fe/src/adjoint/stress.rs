// SPDX-License-Identifier: AGPL-3.0-or-later
//! The largest von Mises stress as a smooth number: the place of the largest
//! one jumps, and with it the change; a mean over the volume that weighs high
//! stresses most does not.
//!
//! The weights are a power of the stress itself, `∫ s^(p+1) / ∫ s^p`. The
//! usual mean `(∫ s^p / V)^(1/p)` also grows when more of the volume is under
//! high stress, though the largest one stays; here that cancels.

use super::acting::warm_at;
use super::domain::{gradient, stress, through};
use super::round::both;
use super::State;
use crate::assembly::poll;
use crate::conditions::quadrature::{VolumePoint, VolumeRule};
use crate::conditions::vector::{add, dot, scale, sub, M3, V3};
use crate::conditions::{tets, ConditionError};

/// Higher ones follow the largest stress closer, but the changes then come
/// from fewer and fewer elements. docs/design/adjoint.md has a table.
const POWER: i32 = 24;

/// A ball in which the largest stress is looked for: it counts in full in the
/// middle and not at all from `radius` on, `(1 - (d / radius)²)²` between. It
/// stays where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Within {
    pub middle: V3,
    pub radius: f64,
}

impl Within {
    /// How much a place counts, and how that changes with the place.
    pub fn weight(&self, x: V3) -> (f64, V3) {
        let way = sub(x, self.middle);
        let size = self.radius * self.radius;
        let rest = 1.0 - dot(way, way) / size;
        match rest > 0.0 {
            true => (rest * rest, scale(way, -4.0 * rest / size)),
            false => (0.0, [0.0; 3]),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SmoothStress {
    /// The mean, MPa.
    pub mean: f64,
    /// How the largest stress changes with each displacement, three per node,
    /// and with the place of each node: `largest / mean` times the change of
    /// the mean, with that quotient held.
    pub by_motion: Vec<f64>,
    pub by_place: Vec<[f64; 3]>,
}

/// The von Mises stress of `s` and how it changes with `s`.
fn von_mises(s: &M3) -> (f64, M3) {
    let third = (s[0][0] + s[1][1] + s[2][2]) / 3.0;
    let mut dev = *s;
    (0..3).for_each(|i| dev[i][i] -= third);
    let size = (1.5 * dev.iter().map(|r| dot(*r, *r)).sum::<f64>()).sqrt();
    let by = if size > 0.0 { 1.5 / size } else { 0.0 };
    (size, dev.map(|r| scale(r, by)))
}

/// Calls `visit` at every point with its element and the nodes of that, its
/// displacement gradient and its stress.
fn everywhere(
    state: &State,
    stopped: &dyn Fn() -> bool,
    mut visit: impl FnMut((usize, &[u32]), &VolumePoint, &M3, &M3),
) -> Result<(), ConditionError> {
    let block = tets(state.mesh)?;
    let rule = VolumeRule::new(state.mesh);
    for e in 0..block.len() {
        poll(e, stopped)?;
        let conn = block.element(e);
        let warm = state.acting.warming.of(state.mesh, e);
        rule.visit(state.mesh, e, |p| {
            let h = gradient(conn, state.displacement, &p.gradient);
            let mut s = stress(state.elastic_of(e), &h);
            let warm = warm_at(&warm, block.ty, p);
            state.acting.warming.taken_from(&mut s, warm);
            visit((e, conn), p, &h, &s);
        })?;
    }
    Ok(())
}

/// Follows the stress whose largest value is `largest`, MPa: everywhere, or
/// that of a part of the body.
pub fn smooth_stress(
    state: &State,
    largest: f64,
    within: Option<Within>,
    stopped: &dyn Fn() -> bool,
) -> Result<SmoothStress, ConditionError> {
    state.check(state.displacement)?;
    if !(largest > 0.0 && largest.is_finite()) {
        return Err(ConditionError::BadValue("the largest stress"));
    }
    // In parts of the largest one, or the powers leave the numbers.
    let weight = |p: &VolumePoint| within.map_or((1.0, [0.0; 3]), |w| w.weight(p.x));
    let (mut below, mut above) = (0.0, 0.0);
    everywhere(state, stopped, |_, p, _, s| {
        let part = von_mises(s).0 / largest;
        let counted = weight(p).0 * p.dv;
        below += part.powi(POWER) * counted;
        above += part.powi(POWER + 1) * counted;
    })?;
    let mean = above / below;
    if !(mean > 0.0 && mean.is_finite()) {
        return Err(ConditionError::BadValue("the stress"));
    }
    let power = f64::from(POWER);
    let count = state.mesh.nodes.len();
    let mut by_motion = vec![0.0; 3 * count];
    let mut by_place: Vec<V3> = vec![[0.0; 3]; count];
    everywhere(state, stopped, |(e, conn), p, h, s| {
        let (counts, turns) = weight(p);
        if counts == 0.0 {
            return;
        }
        let (size, by_stress) = von_mises(s);
        let part = size / largest;
        let whole = p.dv / (below * mean);
        let share = counts * whole;
        let slope = (power + 1.0) * part.powi(POWER) - mean * power * part.powi(POWER - 1);
        // `D` is symmetric: what it does to a strain it does to this.
        let by_gradient = stress(state.elastic_of(e), &by_stress).map(|r| scale(r, slope * share));
        if let Some(round) = state.round {
            let turning = slope * share * both(&round.turned(e, h), &by_stress);
            let by = scale(round.by_corner(&state.mesh.nodes, conn), turning);
            for &n in &conn[..4] {
                let to = &mut by_place[n as usize];
                *to = add(*to, by);
            }
        }
        let grown = largest * part.powi(POWER) * (part - mean) * whole;
        for ((&n, g), v) in conn.iter().zip(p.gradient).zip(p.n) {
            let at = 3 * n as usize;
            for (k, row) in by_gradient.iter().enumerate() {
                by_motion[at + k] += dot(g, *row);
            }
            let turned = scale(through(g, &by_gradient, h), -1.0);
            let to = &mut by_place[n as usize];
            let grown = scale(add(scale(g, counts), scale(turns, v)), grown);
            *to = add(*to, add(grown, turned));
        }
    })?;
    Ok(SmoothStress {
        mean: largest * mean,
        by_motion,
        by_place,
    })
}
