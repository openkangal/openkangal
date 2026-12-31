// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of what moves, and of the mass a closed circuit is filled with.

use super::system::{Now, System, Terms};
use crate::model::Store;
use crate::mover::{Moved, Moves};

/// N in which the balance of forces is counted.
const FORCE: f64 = 1e3;

impl System<'_> {
    /// Where mover `m` is, m or the part of its way, and how fast it goes.
    pub fn moves(&self, x: &[f64], m: usize) -> (f64, f64) {
        let first = self.at.movers + 2 * m;
        let (place, speed) = self.units(m);
        (x[first] * place, x[first + 1] * speed)
    }

    /// What one of its two unknowns stands for.
    pub(super) fn units(&self, m: usize) -> (f64, f64) {
        match &self.net.movers[m].what {
            Moves::Rod(r) => (r.stroke, 1.0),
            Moves::Spool(s) => (1.0, s.quick),
        }
    }

    /// m³ that rods have opened at node `n`.
    pub(super) fn opened(&self, x: &[f64], n: usize) -> f64 {
        let mut sum = 0.0;
        for (m, side) in &self.rooms_of[n] {
            if let Some(rod) = self.net.movers[*m].rod() {
                sum += rod.opens(self.moves(x, *m).0)[*side];
            }
        }
        sum
    }

    /// The pressures on both sides of a rod over that around it, Pa.
    fn over(&self, x: &[f64], rooms: [Option<usize>; 2]) -> [f64; 2] {
        rooms.map(|n| n.map_or(0.0, |n| self.at.pressure(x, n) - self.net.ambient))
    }

    pub(super) fn of_mover(&self, m: usize) -> Vec<usize> {
        let first = self.at.movers + 2 * m;
        let mover = &self.net.movers[m];
        let rooms = mover.rod().map_or([None; 2], |r| r.rooms);
        let told = mover.control().map(|c| self.at.controls + 2 * c + 1);
        [first, first + 1]
            .into_iter()
            .chain(rooms.into_iter().flatten())
            .chain(told)
            .collect()
    }

    pub(super) fn mover_terms(&self, m: usize, x: &[f64], now: &Now, out: &mut Terms) {
        let mover = &self.net.movers[m];
        let row = self.at.movers + 2 * m;
        let (place, speed) = self.moves(x, m);
        let units = self.units(m);
        let goes = now.rate(row, x[row]);
        let hurries = now.rate(row + 1, self.keeps(m, speed));
        match &mover.what {
            Moves::Rod(rod) => {
                let over = self.over(x, rod.rooms);
                if now.is_step() {
                    out.push((row, speed / units.0 - goes));
                    let force = rod.force(now.time, place, speed, over);
                    out.push((row + 1, force / FORCE - hurries));
                } else {
                    // Held where it starts until it is let go.
                    out.push((row, (rod.start - place) / units.0));
                    out.push((row + 1, -speed));
                }
                // Work of the fluid on it, out of the room it is in.
                for ((n, area), way) in rod.rooms.iter().zip(rod.areas).zip([1.0, -1.0]) {
                    if let Some(n) = n {
                        let work = self.at.pressure(x, *n) * area * way * speed;
                        out.push((self.at.nodes + n, -work));
                    }
                }
            }
            Moves::Spool(s) => {
                let wanted = s.wanted(now.time, self.at.signal(x, s.control));
                if now.is_step() {
                    out.push((row, speed - goes));
                    let pulled = s.quick * (wanted - place) - 2.0 * s.damping * speed;
                    out.push((row + 1, pulled - hurries));
                } else {
                    out.push((row, wanted - place));
                    out.push((row + 1, -speed / s.quick));
                }
            }
        }
    }

    /// What of its motion is kept from step to step, in the unit of its second row.
    fn keeps(&self, m: usize, speed: f64) -> f64 {
        match &self.net.movers[m].what {
            Moves::Rod(r) => r.mass * speed / FORCE,
            Moves::Spool(s) => speed / s.quick,
        }
    }

    pub(super) fn stored_moving(&self, x: &[f64], stored: &mut [f64]) {
        for m in 0..self.net.movers.len() {
            let row = self.at.movers + 2 * m;
            stored[row] = x[row];
            stored[row + 1] = self.keeps(m, self.moves(x, m).1);
        }
    }

    pub fn moved(&self, x: &[f64], m: usize) -> Moved {
        let (place, speed) = self.moves(x, m);
        let rod = self.net.movers[m].rod();
        Moved {
            place,
            speed,
            pushed: rod.map_or(0.0, |r| r.pushed(self.over(x, r.rooms))),
            at_end: rod
                .is_some_and(|r| place <= 1e-4 * r.stroke || place >= (1.0 - 1e-4) * r.stroke),
        }
    }

    /// The charge that sets the pressure of node `n` while nothing changes.
    pub(super) fn charge_at(&self, n: usize) -> Option<usize> {
        self.net.charges.iter().position(|c| c.node == n)
    }

    /// The nodes of the circuit of charge `c`.
    pub(super) fn charged(&self, c: usize) -> &[usize] {
        &self.charged[c]
    }

    /// kg in the circuit of charge `c`, its passages counted by what stands at their ends.
    pub fn filled(&self, x: &[f64], c: usize) -> f64 {
        let nodes = &self.charged[c];
        let mut sum = 0.0;
        for n in nodes {
            let volume = match &self.net.nodes[*n].store {
                Store::Filled { volume, .. } => *volume,
                _ => 0.0,
            };
            let pipes: f64 = self.pipes[*n];
            let fluid = self.fluid(x, *n);
            let (p, t) = (self.at.pressure(x, *n), self.temperature(x, *n));
            let stands = match fluid.real() {
                Some(r) => crate::part::stands(&r.at),
                None => fluid.density(p, t),
            };
            sum += volume * fluid.density(p, t) + pipes * stands;
        }
        sum
    }

    pub(super) fn charge_terms(&self, c: usize, x: &[f64], now: &Now, out: &mut Terms) {
        if now.is_step() {
            return;
        }
        let charge = &self.net.charges[c];
        if let Some(row) = self.at.outside[charge.node] {
            out.push((row, 1.0 - self.filled(x, c) / charge.mass));
        }
    }
}
