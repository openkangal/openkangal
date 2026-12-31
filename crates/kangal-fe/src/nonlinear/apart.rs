// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far the points of a metal element with middle nodes keep a change of
//! volume of their own beside the one they share. Design:
//! `docs/design/nonlinear.md`, "Elements".

use super::kind::MOST_POINTS;
use super::plastic::Memory;
use super::solid::{Moved, Sharing, Solid};
use super::swelling::Swelling;
use super::Law;
use crate::volume::HARDLY_CHANGES;

/// The strain that stands for the one of first yield in a body that creeps and
/// has no yield stress, and in one with a law of its own, which does not say it: metals bear about this much without flowing.
const BORNE: f64 = 1e-3;

/// What the points of an element answer to the difference between their change
/// of volume and that of the whole element.
pub struct Apart {
    /// The stiffness against that difference, MPa.
    bulk: f64,
    /// The same without any flow.
    fresh: f64,
    /// The difference at each point, over its volume without load.
    off: [f64; MOST_POINTS],
}

impl Apart {
    /// The mean stress at point `p` beside that of the element.
    pub fn mean(&self, p: usize) -> f64 {
        self.bulk * self.off[p]
    }

    /// The stiffness that belongs to [`Apart::mean`].
    pub(super) fn bulk(&self) -> f64 {
        self.bulk
    }

    /// The change of volume of point `p` less that of the element.
    pub(super) fn off(&self, p: usize) -> f64 {
        self.off[p]
    }

    /// How much of the stiffness without flow is left, 0 to 1.
    pub(super) fn left(&self) -> f64 {
        self.bulk / self.fresh
    }

    /// The energy at point `p` per volume without load.
    pub fn energy(&self, p: usize) -> f64 {
        0.5 * self.bulk * self.off[p] * self.off[p]
    }
}

impl Solid {
    /// Do the points of element `e` keep something of their own? Sharing keeps
    /// plastic flow from locking; an elastic metal needs none, and one element
    /// through a wall bends up to 1.4 times as far with it.
    fn stands_apart(&self, e: usize) -> bool {
        // Laws of their own that share are metals too.
        let flows = self.law.hardening().is_some()
            || self.law.creep().is_some()
            || matches!(self.law, Law::Own(_));
        flows
            && self.sharing(e) == Sharing::Element
            // The linear ones lock in bending already.
            && self.kind(e).ty.is_parabolic()
            && self.law.bulk() < HARDLY_CHANGES * self.law.shear()
    }

    /// The part of the own stiffness that is left after the flow in `memory`: 1
    /// without any, and falling with its square, so that nothing locks at a
    /// limit load.
    fn left(&self, memory: &[Memory]) -> f64 {
        let yields = (self.law.hardening()).map(|h| h.points[0][1] / (3.0 * self.law.shear()));
        let borne = yields.unwrap_or(BORNE);
        let flowed = memory.iter().map(|m| m.gathered + m.crept).sum::<f64>();
        let flowed = flowed / memory.len().max(1) as f64;
        (borne / (borne + flowed)).powi(2)
    }

    /// `ratios`: the present volume of each point of element `e` over its
    /// undeformed one. `memory`: what the points remember of the steps before;
    /// it stays the same within a step, so that forces and stiffness come from
    /// one energy.
    pub(super) fn apart(&self, e: usize, ratios: &[f64], memory: &[Memory]) -> Option<Apart> {
        if !self.stands_apart(e) {
            return None;
        }
        let points = self.points(e);
        let of = |p: usize| ratios[p] * self.swollen(points.start + p);
        let (mut now, mut whole) = (0.0, 0.0);
        for (p, i) in points.clone().enumerate() {
            let volume = self.volume_without_load(i);
            now += volume * of(p);
            whole += volume;
        }
        let mut off = [0.0; MOST_POINTS];
        for (p, off) in off.iter_mut().enumerate().take(points.len()) {
            *off = of(p) - now / whole;
        }
        let fresh = self.here(e).times * self.law.bulk();
        Some(Apart {
            bulk: self.left(memory) * fresh,
            fresh,
            off,
        })
    }

    /// [`Solid::apart`] of element `e` at the displacements `moved` of its nodes;
    /// `memory` of all points of the body.
    pub(super) fn apart_at(
        &self,
        e: usize,
        (moved, large): (&Moved, bool),
        swelling: &Swelling,
        memory: &[Memory],
    ) -> Option<Apart> {
        if !swelling.even || !self.stands_apart(e) {
            return None;
        }
        let points = self.points(e);
        let mut ratios = [1.0; MOST_POINTS];
        for (p, ratio) in ratios.iter_mut().enumerate().take(points.len()) {
            *ratio = Solid::swelling(&self.place(e, p).gradient(moved), large);
        }
        self.apart(e, &ratios, &memory[points])
    }

    /// Books the energy that the flow of this step sets free as work of the flow:
    /// from the next step on less of it is kept.
    pub(super) fn settle(&self, apart: &Apart, memory: &mut [Memory]) {
        let gone = apart.bulk - self.left(memory) * apart.fresh;
        for (m, off) in memory.iter_mut().zip(&apart.off) {
            m.work += 0.5 * gone * off * off;
        }
    }
}

#[cfg(test)]
#[path = "apart_tests.rs"]
mod tests;
