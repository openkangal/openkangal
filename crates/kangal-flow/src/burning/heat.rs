// SPDX-License-Identifier: AGPL-3.0-or-later
//! The heat of the gas that burns: carried, given to walls by touch and by light, and
//! the temperatures that follow.

use super::field::{enthalpy, BurningField, Moves, TOGETHER};
use super::Behind;
use crate::linear::Goal;
use crate::parallel;
use crate::scheme::{Cells, Edge, Means, Transport};
use crate::solve::Medium;
use kangal_burn::{absorption, Mixture, HOTTEST};

/// J/(kg K).
fn capacity(m: &Mixture, t: f64) -> f64 {
    m.heat_capacity(t) / m.mass()
}

/// The temperature at which the gas holds `heat`, J/kg, from a guess; the nearest the
/// data reach where it holds more or less than they know.
fn temperature(m: &Mixture, heat: f64, guess: f64) -> f64 {
    let low = m.lowest();
    let mut t = guess.clamp(low, HOTTEST);
    for _ in 0..30 {
        let next = (t - (enthalpy(m, t) - heat) / capacity(m, t)).clamp(low, HOTTEST);
        let change = (next - t).abs();
        t = next;
        if change < 1e-6 * t {
            break;
        }
    }
    t
}

impl BurningField {
    /// One round of light and heat; gives how far off the last one was, over the heat
    /// at work.
    pub(super) fn heat(&mut self, flow: &Moves, medium: &Medium) -> f64 {
        let (cells, volume) = (flow.cells, flow.cells.volume);
        let (spread, spread_out) = self.spreads(flow, medium);
        let light = self.light(cells);
        let held = parallel::collect(cells.count(), 200, |i| {
            capacity(&self.mixture(i), self.t[i])
        });
        let (mut made, mut taken) = (vec![0.0; held.len()], vec![0.0; held.len()]);
        for (i, [brings, less]) in light.iter().enumerate() {
            taken[i] = less / held[i] * volume[i];
            made[i] = brings * volume[i] + taken[i] * self.enthalpy.value[i];
        }
        let edges: Vec<Edge> = (cells.bounds.iter().enumerate())
            .map(|(i, b)| self.edge(i, b.cell as usize))
            .collect();
        let brings: Vec<f64> = (0..edges.len())
            .map(|i| match self.behind[i] {
                Behind::Open(_) => self.brought(i),
                _ => 0.0,
            })
            .collect();
        let transport = Transport {
            flux: &flow.state.flux,
            seen: &flow.passing.seen,
            flux_out: &flow.passing.out,
            spread: &spread,
            spread_out: &spread_out,
            edges: &edges,
            lit: &[],
            brings: &brings,
            made: &made,
            taken: &taken,
            fixed: None,
            pace: TOGETHER,
            first_order: false,
        };
        let goal = Goal {
            part: 1e-2,
            rounds: 15,
        };
        let off = self.enthalpy.round(cells, &transport, Means::Grid(goal));
        let slope = self.enthalpy.gradient(cells);
        self.entering = (0..edges.len())
            .map(|i| self.enthalpy.enters(cells, &transport, &slope, i))
            .collect();
        for (i, c, s) in cells.outer() {
            let t = self.t_at[i];
            self.films[i] = spread_out[i] / s.apart * capacity(&self.mixture(c), t);
            if let Some(g) = &self.glow {
                self.entering[i] += g.entering(i);
                if !matches!(self.behind[i], Behind::Gives(_)) {
                    self.films[i] += g.film(t);
                }
            }
        }
        off / self.at_work(flow).max(f64::MIN_POSITIVE)
    }

    /// What light brings to each cell and by how much less when it is warmer.
    fn light(&mut self, cells: &Cells) -> Vec<[f64; 2]> {
        let Some(mut glow) = self.glow.take() else {
            return vec![[0.0; 2]; cells.count()];
        };
        let takes_up = parallel::collect(cells.count(), 200, |i| {
            absorption(&self.mixture(i), self.t[i], self.burning.pressure)
        });
        let out = glow.round(cells, &self.behind, &takes_up, [&self.t, &self.t_at]);
        self.glow = Some(glow);
        out
    }

    /// The condition for the heat at a piece beside cell `c`: a temperature is told by
    /// the heat that the gas there would hold.
    fn edge(&self, i: usize, c: usize) -> Edge {
        match self.behind[i] {
            Behind::Holds(t) => Edge::Value(enthalpy(&self.mixture(c), t)),
            Behind::Gives(q) => Edge::Enters(q),
            Behind::Open(_) => Edge::Enters(0.0),
            Behind::Loses { film, outside } => {
                let (m, t) = (self.mixture(c), self.t_at[i]);
                // Light warms the wall, the less the warmer it is.
                let (shines, more) =
                    (self.glow.as_ref()).map_or((0.0, 0.0), |g| (-g.entering(i), g.film(t)));
                let both = film + more;
                let as_warm = (film * outside + more * t + shines) / both;
                let held = capacity(&m, t);
                Edge::Film(both / held, enthalpy(&m, t) + held * (as_warm - t))
            }
        }
    }

    /// The heat of the fuel that enters, of the walls, and a little of what is warm.
    fn at_work(&self, flow: &Moves) -> f64 {
        let (mut fed, mut walls, mut passes) = (0.0, 0.0, 0.0);
        for (i, _, s) in flow.cells.outer() {
            let enters = (-flow.passing.out[i]).max(0.0);
            fed += enters * self.brings[i].0.unburnt * self.chemistry.heat[0];
            walls += (self.entering[i] * s.size).abs();
            passes += enters;
        }
        let (low, high) =
            (self.t.iter()).fold((f64::MAX, 0.0f64), |(l, h), t| (l.min(*t), h.max(*t)));
        fed + 0.5 * walls + passes * 1000.0 * 0.1 * (high - low)
    }

    pub(super) fn temperatures(&mut self, cells: &Cells) {
        self.t = parallel::collect(cells.count(), 2000, |i| {
            temperature(&self.mixture(i), self.enthalpy.value[i], self.t[i])
        });
        self.t_at = (cells.bounds.iter().enumerate())
            .map(|(i, b)| match self.behind[i] {
                Behind::Holds(t) => t,
                Behind::Open(_) => self.t[b.cell as usize],
                Behind::Gives(_) | Behind::Loses { .. } => {
                    let m = self.mixture(b.cell as usize);
                    temperature(&m, self.enthalpy.at[i], self.t_at[i])
                }
            })
            .collect();
    }
}

impl crate::heat::Warm for BurningField {
    fn temperature(&self) -> &[f64] {
        &self.shown
    }

    fn at(&self) -> &[f64] {
        &self.shown_at
    }

    fn entering(&self) -> &[f64] {
        &self.entering
    }

    fn films(&self) -> &[f64] {
        &self.films
    }

    fn through_skin(&self, sizes: &[f64]) -> f64 {
        self.entering.iter().zip(sizes).map(|(q, s)| q * s).sum()
    }
}
