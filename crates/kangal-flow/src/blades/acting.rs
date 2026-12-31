// SPDX-License-Identifier: AGPL-3.0-or-later
//! Discs of blades among the cells: their push follows the flow in them round by round, and
//! their blades are turned until they push as much as is held.

use super::{BladedDisc, DiscSeen, Load};
use crate::parallel;
use crate::scheme::Cells;
use crate::solve::share_of;
use glam::DVec3;
use std::f64::consts::PI;

/// The part of a new push that is taken each round.
const EASED: f64 = 0.3;
/// Rounds between two turns of the blades, and what may be left of the thrust then.
const ROUNDS: usize = 50;
const LEFT: f64 = 1e-3;
/// The first turn of the blades, and the largest one at once, rad.
const FIRST: f64 = 0.01;
const FAR: f64 = 0.05;

/// A cell in the disc.
struct Part {
    cell: usize,
    /// The square metres of the disc it stands for, and its radius, m.
    area: f64,
    radius: f64,
    /// The way the disc turns there.
    around: DVec3,
}

struct Working {
    disc: BladedDisc,
    parts: Vec<Part>,
    /// Of each part, eased.
    loads: Vec<Load>,
    turned: f64,
    /// Since the blades were turned last.
    rounds: usize,
    /// The turn before and the thrust it gave.
    before: Option<[f64; 2]>,
}

#[derive(Default)]
pub(crate) struct Rotors {
    all: Vec<Working>,
}

impl Working {
    fn new(cells: &Cells, disc: &BladedDisc) -> Working {
        let (hub, tip) = (disc.hub(), disc.tip());
        let flat = |p: DVec3| {
            let v = p - disc.middle;
            let along = v.dot(disc.toward);
            (along, v - disc.toward * along)
        };
        let depth = |p: DVec3| {
            let (along, out) = flat(p);
            let r = out.length();
            (tip - r)
                .min(r - hub)
                .min(0.5 * disc.thickness - along.abs())
        };
        let hand = disc.turns.signum();
        let mut parts: Vec<Part> = (0..cells.count())
            .filter_map(|cell| {
                let inside = share_of(cells, cell, &depth);
                let (_, out) = flat(cells.centre[cell]);
                (inside > 0.0).then(|| Part {
                    cell,
                    area: inside * cells.volume[cell] / disc.thickness,
                    // The middle of a cell at the rim may lie outside of it.
                    radius: out.length().clamp(hub, tip),
                    around: disc.toward.cross(out).normalize_or_zero() * hand,
                })
            })
            .collect();
        // The cells of the rim are cut by steps: together they are the whole disc.
        let whole: f64 = parts.iter().map(|p| p.area).sum();
        let scale = PI * (tip * tip - hub * hub) / whole.max(f64::MIN_POSITIVE);
        parts.iter_mut().for_each(|p| p.area *= scale);
        Working {
            loads: vec![Load::default(); parts.len()],
            parts,
            turned: disc.turned,
            rounds: 0,
            before: None,
            disc: disc.clone(),
        }
    }

    fn thrust(&self) -> f64 {
        let all = self.parts.iter().zip(&self.loads);
        all.map(|(p, l)| p.area * l.through).sum()
    }

    /// Lets the loads follow the flow, and the blades the thrust that is held.
    fn follow(&mut self, u: &[DVec3], density: &[f64]) {
        let (disc, parts, turned) = (&self.disc, &self.parts, self.turned);
        let new = parallel::collect(parts.len(), 100, |i| {
            let p = &parts[i];
            let own = u[p.cell];
            let seen = [own.dot(disc.toward), own.dot(p.around)];
            disc.load(p.radius, seen, density[p.cell], turned)
        });
        let first = self.rounds == 0 && self.before.is_none();
        let part = if first { 1.0 } else { EASED };
        for (old, new) in self.loads.iter_mut().zip(new) {
            old.through += (new.through - old.through) * part;
            old.around += (new.around - old.around) * part;
            old.beyond = new.beyond;
        }
        self.rounds += 1;
        if self.rounds >= ROUNDS && !self.rests() {
            self.turn();
        }
    }

    /// By the line through the last two thrusts.
    fn turn(&mut self) {
        let Some(held) = self.disc.held else { return };
        let now = self.thrust();
        let step = match self.before {
            Some([turned, thrust]) if (now - thrust) * (self.turned - turned) > 0.0 => {
                (held - now) * (self.turned - turned) / (now - thrust)
            }
            // More angle, more thrust.
            _ => FIRST * (held - now).signum(),
        };
        self.before = Some([self.turned, now]);
        self.turned += step.clamp(-FAR, FAR);
        self.rounds = 0;
    }

    fn rests(&self) -> bool {
        let is = |held: f64| (self.thrust() - held).abs() <= LEFT * held;
        self.disc.held.is_none_or(is)
    }

    fn seen(&self, u: &[DVec3]) -> DiscSeen {
        let all = || self.parts.iter().zip(&self.loads);
        let area: f64 = self.parts.iter().map(|p| p.area).sum();
        let area = area.max(f64::MIN_POSITIVE);
        let moment: f64 = all().map(|(p, l)| p.area * l.around * p.radius).sum();
        let through = |p: &Part| p.area * u[p.cell].dot(self.disc.toward);
        DiscSeen {
            thrust: self.thrust(),
            moment,
            power: moment * self.disc.turns.abs(),
            through: self.parts.iter().map(through).sum::<f64>() / area,
            turned: self.turned,
            beyond: all()
                .filter(|(_, l)| l.beyond)
                .map(|(p, _)| p.area)
                .sum::<f64>()
                / area,
        }
    }
}

impl Rotors {
    pub fn new(cells: &Cells, discs: &[BladedDisc]) -> Rotors {
        Rotors {
            all: discs.iter().map(|d| Working::new(cells, d)).collect(),
        }
    }

    /// Does one of them lie where there is no fluid?
    pub fn is_lost(&self) -> bool {
        self.all.iter().any(|w| w.parts.is_empty())
    }

    pub fn follow(&mut self, u: &[DVec3], density: &[f64]) {
        self.all.iter_mut().for_each(|w| w.follow(u, density));
    }

    /// Do all push what they are held at?
    pub fn rest(&self) -> bool {
        self.all.iter().all(Working::rests)
    }

    /// Adds their push to that of each cell, N/m³.
    pub fn push(&self, volume: &[f64], force: &mut [DVec3]) {
        for w in &self.all {
            for (p, l) in w.parts.iter().zip(&w.loads) {
                let push = w.disc.toward * l.through + p.around * l.around;
                force[p.cell] += push * (p.area / volume[p.cell]);
            }
        }
    }

    pub fn seen(&self, u: &[DVec3]) -> Vec<DiscSeen> {
        self.all.iter().map(|w| w.seen(u)).collect()
    }
}
