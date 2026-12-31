// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gas that is shut in presses back (`docs/design/flow-two-fluids.md`, "Gas that is shut
//! in"). A room of gas that no path of gas joins to an opening is one state: its pressure
//! follows from its volume. The change of its volume in a step stands in the equation of the
//! pressure itself, so the push is that at the end of the step.

use super::advect::Passed;
use super::case::Cushion;
use super::rims::Rim;
use super::state::{Room, State};
use glam::DVec3;

/// Of no pocket: liquid, or a bubble too small to have a state of its own.
const NONE: u32 = u32::MAX;
/// Joined to an opening.
const OPEN: u32 = u32::MAX - 1;
/// A cell with less liquid than this belongs to the gas it touches.
const GAS: f64 = 0.5;
/// Beside it, one with more gas than this counts too.
const SOME: f64 = 1e-6;
/// Of its largest cell a pocket has at least this volume, or its state is given up.
const LEAST: f64 = 0.1;

pub(super) struct Pockets {
    law: Cushion,
    /// By cell.
    of: Vec<u32>,
    all: Vec<Pocket>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Pocket {
    /// The volume its gas would have at the pressure around, m³: it adds up when pockets
    /// join, and is shared out when one parts.
    amount: f64,
    volume: f64,
    /// Pa, absolute.
    pressure: f64,
}

/// The gas in cell `c`, m³.
fn gas(room: &Room, share: &[f64], c: usize) -> f64 {
    (1.0 - share[c]).clamp(0.0, 1.0) * room.cells.volume[c]
}

/// The room of gas each cell belongs to, and how many are shut in.
///
/// `enters`: the liquid behind each piece of the boundary; where it stands there is no way out
/// for gas.
fn rooms(room: &Room, share: &[f64], enters: &[f64]) -> (Vec<u32>, usize) {
    let cells = &room.cells;
    let beside = |c: usize| {
        (cells.skin.faces(c)).map(move |(f, second)| {
            let face = &cells.faces[f];
            (if second { face.from } else { face.to }) as usize
        })
    };
    let is_gas = |c: usize| share[c] < GAS;
    let opens = |c: usize| {
        let mut own = cells.skin.bounds(c);
        own.any(|k| matches!(room.rims[k], Rim::Open { .. }) && enters[k] < 1.0)
    };
    let mut of = vec![NONE; share.len()];
    let mut count = 0;
    let mut to_see = Vec::new();
    let mut seen = Vec::new();
    for first in 0..share.len() {
        if of[first] != NONE || !is_gas(first) {
            continue;
        }
        let own = count as u32;
        of[first] = own;
        to_see.push(first);
        seen.clear();
        let mut is_open = false;
        while let Some(c) = to_see.pop() {
            seen.push(c);
            is_open |= opens(c);
            for n in beside(c) {
                if of[n] == NONE && is_gas(n) {
                    of[n] = own;
                    to_see.push(n);
                }
            }
        }
        if is_open {
            seen.iter().for_each(|c| of[*c] = OPEN);
        } else {
            count += 1;
        }
    }
    // The gas in the cells of the surface goes with what it touches; the open air first.
    let edges: Vec<(usize, u32)> = (0..share.len())
        .filter(|c| of[*c] == NONE && 1.0 - share[*c] > SOME)
        .filter_map(|c| {
            let own = beside(c).map(|n| of[n]).filter(|l| *l != NONE);
            let near = own.min_by_key(|l| (*l != OPEN, *l));
            near.map(|l| (c, l))
        })
        .collect();
    edges.into_iter().for_each(|(c, l)| of[c] = l);
    (of, count)
}

impl Pockets {
    /// At the start every pocket has the pressure around.
    pub fn new(room: &Room, s: &State, law: Cushion) -> Pockets {
        let share = &s.share;
        let (of, count) = rooms(room, share, &s.enters);
        let mut all = vec![Pocket::default(); count];
        for (c, own) in of.iter().enumerate().filter(|o| *o.1 < OPEN) {
            all[*own as usize].amount += gas(room, share, c);
        }
        let mut out = Pockets { law, of, all };
        out.press(room, share);
        out
    }

    /// Volumes and pressures of the amounts there are; what is too small is given up.
    fn press(&mut self, room: &Room, share: &[f64]) {
        let mut largest = vec![0.0f64; self.all.len()];
        self.all.iter_mut().for_each(|p| p.volume = 0.0);
        for (c, own) in self.of.iter().enumerate().filter(|o| *o.1 < OPEN) {
            let own = *own as usize;
            self.all[own].volume += gas(room, share, c);
            largest[own] = kangal_field::larger(largest[own], room.cells.volume[c]);
        }
        let mut kept = Vec::with_capacity(self.all.len());
        let mut to = vec![NONE; self.all.len()];
        for (i, p) in self.all.iter().enumerate() {
            if p.volume > LEAST * largest[i] && p.amount > 0.0 {
                to[i] = kept.len() as u32;
                let pressure = self.law.around * (p.amount / p.volume).powf(self.law.power);
                kept.push(Pocket { pressure, ..*p });
            }
        }
        for own in self.of.iter_mut().filter(|o| **o < OPEN) {
            *own = to[*own as usize];
        }
        self.all = kept;
    }

    /// The volume gas of `pressure`, Pa absolute, would have at the pressure around, over its own.
    fn dense(&self, pressure: f64) -> f64 {
        (pressure.max(0.0) / self.law.around).powf(self.law.power.recip())
    }

    /// The pockets after a step: `s` is still as it was before it, `passed` is what moved.
    pub fn follow(&mut self, room: &Room, s: &State, passed: &Passed, step: f64) {
        let cells = &room.cells;
        let share = &passed.share;
        // What a pump takes out of a pocket, or lets in.
        for k in 0..cells.bounds.len() {
            let own = self.of[cells.bounds[k].cell as usize];
            if own < OPEN {
                let left = s.out[k] * step - passed.bounds[k];
                let pressure = self.all[own as usize].pressure;
                let dense = self.dense(pressure);
                let p = &mut self.all[own as usize];
                p.amount = (p.amount - left * dense).max(0.0);
            }
        }
        let (of, count) = rooms(room, share, &s.enters);
        // How the gas of each old pocket lies in the new ones, by volume.
        let mut whole = vec![0.0; self.all.len()];
        for (c, before) in self.of.iter().enumerate().filter(|o| *o.1 < OPEN) {
            if of[c] != NONE {
                whole[*before as usize] += gas(room, share, c);
            }
        }
        let mut all = vec![Pocket::default(); count];
        for (c, own) in of.iter().enumerate().filter(|o| *o.1 < OPEN) {
            let gas = gas(room, share, c);
            all[*own as usize].amount += match self.of[c] {
                // A bubble, or a place the liquid just left: its gas is that of the others.
                NONE => 0.0,
                OPEN => {
                    let level = room.level(s.planes[c].as_ref(), c, DVec3::ZERO, s.pull);
                    let over = s.pressure[c] + s.density[c] * level;
                    gas * self.dense(self.law.around + over)
                }
                before if whole[before as usize] > 0.0 => {
                    self.all[before as usize].amount * gas / whole[before as usize]
                }
                _ => 0.0,
            };
        }
        self.all = all;
        self.of = of;
        self.press(room, share);
    }

    /// How fast the gas in cell `c` grows, 1/s, by its reduced pressure `p`: `known - eased p`.
    /// `s` has the shares after the step.
    pub fn grows(&self, room: &Room, s: &State, c: usize, step: f64) -> [f64; 2] {
        let own = self.of[c];
        if own >= OPEN {
            return [0.0; 2];
        }
        let p = &self.all[own as usize];
        let eased = (1.0 - s.share[c]).clamp(0.0, 1.0) / (self.law.power * p.pressure * step);
        let level = room.level(s.planes[c].as_ref(), c, DVec3::ZERO, s.pull);
        let known = p.pressure - self.law.around - s.density[c] * level;
        [eased * known, eased]
    }

    /// The volume of each, m³, and its pressure, Pa over that around.
    pub fn told(&self) -> Vec<[f64; 2]> {
        let own = |p: &Pocket| [p.volume, p.pressure - self.law.around];
        self.all.iter().map(own).collect()
    }

    /// Seconds in which the stiffest pocket turns by a radian on the liquid of `density`: a
    /// ball of its size, which swings faster than any other shape.
    pub fn quickest(&self, density: f64) -> f64 {
        let own = |p: &Pocket| {
            let stiff = self.law.power * p.pressure / (density * p.volume.powf(2.0 / 3.0));
            stiff.sqrt().recip()
        };
        self.all.iter().map(own).fold(f64::INFINITY, f64::min)
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
}
