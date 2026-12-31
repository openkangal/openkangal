// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a steady field starts from beside the bodies and currents: an even
//! field from outside, and what earlier fields left of the magnets.

use super::equations::Equations;
use super::laws::{Law, MagnetCurve};
use super::model::{MagneticModel, Winding};
use super::result::MagneticState;
use crate::{ElectroError, RoundEdge, WallEdge, ROUND};
use kangal_field::vec3::{cross, dot, norm, V3};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Given<'a> {
    /// The flux density there would be without the bodies, V·s/mm². Only the
    /// answer of the bodies is unknown then, so in empty space it brings no
    /// error of the mesh.
    pub even: V3,
    /// What is left of the remanence of each element, as a part of it; empty:
    /// all of it. Only a [`Law::Magnet`] uses it.
    pub shares: &'a [f64],
}

/// How far a direction may be off a side it has to lie in or stand on.
const SQUARE: f64 = 1e-9;

impl Given<'_> {
    pub(super) fn check(&self, model: &MagneticModel) -> Result<(), ElectroError> {
        let bad = |what: &str| Err(ElectroError::BadValue(what.into()));
        let count = model.mesh.tets.len();
        let known = self.shares.is_empty() || self.shares.len() == count;
        if !known || !self.shares.iter().all(|s| (-1.0..=1.0).contains(s)) {
            return bad("what is left of the magnets");
        }
        if !self.even.iter().all(|v| v.is_finite()) {
            return bad("the field from outside");
        }
        let size = norm(self.even);
        if size == 0.0 {
            return Ok(());
        }
        let no_way = |why: &str| Err(ElectroError::NoWay(why.into()));
        if model.materials[0].law != Law::Straight(1.0) {
            return no_way("a field from outside needs empty space or air around the bodies");
        }
        let sides: BTreeSet<u8> = model.mesh.outer.iter().map(|f| f.side).collect();
        for side in sides {
            if side == ROUND {
                if model.outside.round != RoundEdge::Open {
                    return no_way("a field from outside cannot get through a closed round side");
                }
                continue;
            }
            let across = self.even[usize::from(side) / 2].abs() / size;
            let fits = match model.outside.walls[usize::from(side)] {
                WallEdge::Along => across < SQUARE,
                WallEdge::Across => across > 1.0 - SQUARE,
            };
            if !fits {
                return no_way(
                    "a field from outside has to run along the flat sides of the room, or stand \
                     on them where the field is said to stand on them",
                );
            }
        }
        Ok(())
    }

    /// The flux it sends through all turns of a winding, V·s: that of the
    /// potential `B × r / 2`.
    pub(super) fn linkage(&self, model: &MagneticModel, w: &Winding) -> f64 {
        let one = |(t, j): &(u32, V3)| {
            let t = *t as usize;
            let a = cross(self.even, model.mesh.centre(t));
            0.5 * model.mesh.volume(t) * dot(*j, a)
        };
        w.turns * w.density.iter().map(one).sum::<f64>()
    }
}

/// What is left of each element of the magnets after the solved `state`; to
/// be asked for at its end only, for a step on the way there may go too far.
pub fn weakened(model: &MagneticModel, state: &MagneticState, shares: &[f64]) -> Vec<f64> {
    let own = |t: usize| {
        let before = shares.get(t).copied().unwrap_or(1.0);
        let material = &model.materials[model.mesh.region[t] as usize];
        let Law::Magnet(curve) = &material.law else {
            return before;
        };
        let kept = material.remanence.at(model.mesh.centre(t));
        let size = norm(kept);
        if size == 0.0 {
            return before;
        }
        curve.share_after(dot(state.field[t], kept) / size, before)
    };
    (0..model.mesh.tets.len()).map(own).collect()
}

/// Is a magnet with this `share` of its remanence beyond its knee?
pub fn is_beyond_knee(share: f64) -> bool {
    MagnetCurve::is_beyond(share)
}

/// How well the bodies keep a field from outside away from what they close
/// in: how many times weaker it is there in the mean and at the worst place.
/// `None` when they close in nothing.
pub fn shielding(model: &MagneticModel, state: &MagneticState, even: V3) -> Option<[f64; 2]> {
    let mesh = model.mesh;
    let mut open = mesh.outer.iter().filter(|f| f.side == ROUND).peekable();
    open.peek()?;
    // From the round side through the room, over shared nodes of elements.
    let mut reached = vec![false; mesh.nodes.len()];
    open.for_each(|f| f.nodes.iter().for_each(|v| reached[*v as usize] = true));
    let mut left: Vec<usize> = (0..mesh.tets.len())
        .filter(|t| mesh.region[*t] == 0)
        .collect();
    loop {
        let before = left.len();
        left.retain(|t| {
            // A corner or an edge on the skin of a body is no way through.
            let on = mesh.tets[*t].iter().filter(|v| reached[**v as usize]);
            let is_open = on.count() >= 3;
            if is_open {
                mesh.tets[*t]
                    .iter()
                    .for_each(|v| reached[*v as usize] = true);
            }
            !is_open
        });
        if left.len() == before {
            break;
        }
    }
    let (mut sum, mut volume, mut larger) = (0.0, 0.0, 0.0);
    for t in left {
        let (own, size) = (mesh.volume(t), norm(state.flux[t]));
        sum += own * size;
        volume += own;
        larger = kangal_field::larger(larger, size);
    }
    let size = norm(even);
    (volume > 0.0 && size > 0.0).then(|| [size * volume / sum, size / larger])
}

impl Equations<'_> {
    /// Takes in what a field starts from.
    pub fn start(&mut self, given: &Given) {
        self.even = given.even;
        self.shares = given.shares.to_vec();
    }
}
