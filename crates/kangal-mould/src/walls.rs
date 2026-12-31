// SPDX-License-Identifier: AGPL-3.0-or-later
//! The walls and what flows through them at one moment, for the filling and
//! the packing (docs/design/moulding.md, "The pressure", "Across the wall").

use crate::cavity::Cavity;
use crate::gap::{cooled, Changes, Gap, Layers, Mould, Through};
use crate::melt::Flowing;
use crate::pressure::Equations;
use crate::MouldError;
use glam::DVec3;
use std::sync::Mutex;

/// Of the pressure at the gates and of what flows, from round to round.
const SETTLED: f64 = 2e-3;
const ROUNDS: usize = 25;
/// The change of what a wall lets through is taken this much further: with a
/// melt that thins it comes from one side.
const FURTHER: f64 = 1.3;
/// Slower than this part of the usual speed a wall lets through as much as at
/// that speed.
const SLOW: f64 = 1e-3;
/// Of the usual: what a frozen wall lets through, so that the equations have
/// one solution.
const SHUT: f64 = 1e-9;
/// How many pieces or nodes one thread takes at a time.
const SHARE: usize = 1500;

/// What drives the melt at a moment.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Drive {
    /// mm³/s.
    Flow(f64),
    /// MPa.
    Pressure(f64),
}

/// The walls and what flows through them; filling and packing share it.
pub(crate) struct Walls<'a> {
    pub cavity: &'a Cavity,
    pub flowing: &'a Flowing<'a>,
    pub layers: &'static Layers,
    pub gaps: Vec<Gap>,
    pub full: Vec<bool>,
    pub pressure: Vec<f64>,
    pub equations: Equations,
    /// Of each piece: the logarithm of its slope, what it lets through, and
    /// how fast its melt goes, mm/s.
    pub slopes: Vec<f64>,
    pub lets: Vec<f64>,
    pub speeds: Vec<DVec3>,
}

/// `run` for each of `0..count` on several threads, in order.
pub(crate) fn each<T: Send>(count: usize, run: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let found = Mutex::new(Vec::new());
    let shares: Vec<usize> = (0..count).step_by(SHARE).collect();
    kangal_linsolve::in_parallel(shares, |first| {
        let own: Vec<T> = (first..count.min(first + SHARE)).map(&run).collect();
        found.lock().expect("no share panics").push((first, own));
    });
    let mut found = found.into_inner().expect("no share panics");
    found.sort_by_key(|f| f.0);
    found.into_iter().flat_map(|f| f.1).collect()
}

impl<'a> Walls<'a> {
    pub fn new(cavity: &'a Cavity, flowing: &'a Flowing<'a>, start: Gap) -> Walls<'a> {
        let pieces = cavity.pieces.len();
        Walls {
            cavity,
            flowing,
            layers: Layers::all(),
            gaps: vec![start; cavity.nodes()],
            full: vec![false; cavity.nodes()],
            pressure: vec![0.0; cavity.nodes()],
            equations: Equations::new(cavity),
            slopes: vec![0.0; pieces],
            lets: vec![0.0; pieces],
            speeds: vec![DVec3::ZERO; pieces],
        }
    }

    /// What a piece lets through with the mean layers and pressure of its
    /// full corners; `None` when none is.
    pub fn state(&self, e: usize) -> Option<Through<'a>> {
        let own = self.cavity.pieces[e].nodes.map(|n| n as usize);
        let mut sum = Gap::even(0.0);
        let (mut p, mut count) = (0.0, 0.0);
        for n in own.into_iter().filter(|n| self.full[*n]) {
            for (a, b) in sum.0.iter_mut().zip(&self.gaps[n].0) {
                *a += b;
            }
            p += self.pressure[n];
            count += 1.0;
        }
        if count == 0.0 {
            return None;
        }
        sum.0.iter_mut().for_each(|t| *t /= count);
        let thick = self.cavity.walls[e].thick;
        let (f, l) = (self.flowing, self.layers);
        Some(Through::new(f, l, &sum, p / count, thick))
    }

    /// The usual speed: that of the flow through the pieces that take part.
    fn usual(&self) -> f64 {
        let (mut sum, mut all) = (0.0, 0.0);
        for (p, v) in self.cavity.pieces.iter().zip(&self.speeds) {
            let v = v.length();
            if v > 0.0 {
                sum += p.volume * v;
                all += p.volume;
            }
        }
        if all > 0.0 {
            sum / all
        } else {
            0.0
        }
    }

    /// The pressures under `drive` at `gates`, with all other full nodes free
    /// and the front at 0. Gives the pressure at the gates and the flow, or
    /// `None` when nothing flows any more. `first`: a speed to begin with.
    pub fn press(
        &mut self,
        gates: &[u32],
        drive: Drive,
        first: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Option<(f64, f64)>, MouldError> {
        let is_gate = {
            let mut own = vec![false; self.cavity.nodes()];
            gates.iter().for_each(|n| own[*n as usize] = true);
            own
        };
        let free: Vec<u32> = (0..self.cavity.nodes() as u32)
            .filter(|n| self.full[*n as usize] && !is_gate[*n as usize])
            .collect();
        let states: Vec<Option<Through>> = each(self.lets.len(), |e| self.state(e));
        let mut last = (0.0, 0.0);
        for round in 0..ROUNDS {
            if stopped() {
                return Err(MouldError::Stopped);
            }
            self.let_through(&states, first, round);
            let lets = &self.lets;
            self.equations
                .fill(self.cavity, |e| states[e].is_some().then_some(lets[e]));
            // The equations are in proportion to the pressure at the gates.
            let before = gates.first().map_or(0.0, |n| self.pressure[*n as usize]);
            let guess = if before > 0.0 { before } else { 1.0 };
            for n in 0..self.pressure.len() {
                if is_gate[n] {
                    self.pressure[n] = guess;
                } else if !self.full[n] {
                    self.pressure[n] = 0.0;
                }
            }
            self.equations
                .solve(&free, &mut self.pressure, None, None, stopped)?;
            let into = |n: &u32| -self.equations.inflow(*n as usize, &self.pressure);
            let flow: f64 = gates.iter().map(into).sum();
            if !(flow > 0.0) {
                return Ok(None);
            }
            let factor = match drive {
                Drive::Flow(q) => q / flow,
                Drive::Pressure(p) => p / guess,
            };
            self.pressure.iter_mut().for_each(|p| *p *= factor);
            self.speeds = self.flows(&states);
            let now = (factor * guess, factor * flow);
            let far = |a: f64, b: f64| (a - b).abs() > SETTLED * a;
            if round > 0 && !far(now.0, last.0) && !far(now.1, last.1) {
                return Ok(Some(now));
            }
            last = now;
        }
        // Close enough to go on: the next step begins where this one ended.
        Ok(Some(last))
    }

    /// What each piece lets through at the speed it has now.
    pub fn let_through(&mut self, states: &[Option<Through>], first: f64, round: usize) {
        let usual = match self.usual() {
            v if v > 0.0 => v,
            _ => first,
        };
        let of = |e: usize| {
            let Some(t) = &states[e] else {
                return (0.0, 0.0);
            };
            let own = self.speeds[e].length();
            // One the front just reached has no speed of its own yet.
            let speed = if own == 0.0 {
                usual
            } else {
                own.max(SLOW * usual)
            };
            match t.slope(speed, self.slopes[e]) {
                Some(g) => (g, speed / g.exp()),
                None => (0.0, 0.0),
            }
        };
        let found = each(states.len(), of);
        let most = kangal_field::largest(found.iter().map(|f| f.1));
        for (e, (slope, lets)) in found.into_iter().enumerate() {
            let now = lets.max(SHUT * most);
            let before = self.lets[e];
            self.slopes[e] = slope;
            self.lets[e] = match round > 0 && before > 0.0 && lets > 0.0 {
                true => before * (now / before).powf(FURTHER),
                false => now,
            };
        }
    }

    pub fn flows(&self, states: &[Option<Through>]) -> Vec<DVec3> {
        let of = |e: usize| {
            if states[e].is_none() {
                return DVec3::ZERO;
            }
            let p = &self.cavity.pieces[e];
            let own = p.nodes.iter().zip(&p.slopes);
            let slope: DVec3 = own.map(|(n, s)| self.pressure[*n as usize] * *s).sum();
            -self.lets[e] * slope
        };
        each(self.lets.len(), of)
    }

    /// The layers of the full nodes `seconds` later: they cool, are sheared
    /// and get new melt from upstream. Gates get it at `comes`.
    pub fn warm_up(&mut self, gates: &[u32], comes: f64, mould: Mould, seconds: f64) {
        let c = self.cavity;
        let speeds = c.to_nodes(|e| (self.lets[e] > 0.0).then(|| self.speeds[e]));
        // The slope there is, not the one a wall that is nearly frozen would ask
        // for at the least speed counted with: beside it that would heat an open
        // wall without end.
        let steep = |e: usize| DVec3::new(self.speeds[e].length() / self.lets[e], 0.0, 0.0);
        let steep = c.to_nodes(|e| (self.speeds[e] != DVec3::ZERO).then(|| steep(e)));
        let is_gate = {
            let mut own = vec![false; c.nodes()];
            gates.iter().for_each(|n| own[*n as usize] = true);
            own
        };
        // What flows and is heated is found from the layers before the step.
        let changes: Vec<Option<Changes>> = each(c.nodes(), |n| {
            let slope = steep[n].x;
            if !self.full[n] || c.room[n] == 0.0 {
                return None;
            }
            let mut out = Changes::none();
            if slope > 0.0 {
                let gap = &self.gaps[n];
                let thick = c.node_walls[n].thick;
                let t = Through::new(self.flowing, self.layers, gap, self.pressure[n], thick);
                if !t.is_shut() {
                    (out.renewed, out.heat) = t.profile(slope.ln());
                }
            }
            Some(out)
        });
        // From high pressure to low, so that what comes from upstream is
        // there already.
        let mut order: Vec<usize> = (0..c.nodes()).filter(|n| changes[*n].is_some()).collect();
        order.sort_by(|a, b| {
            let own = self.pressure[*b].total_cmp(&self.pressure[*a]);
            own.then(a.cmp(b))
        });
        let mut changes = changes;
        for n in order {
            let Some(mut own) = changes[n].take() else {
                continue;
            };
            if is_gate[n] {
                // The melt behind a gate is as warm as it comes for as long as
                // it flows.
                let speed = speeds[n].length();
                let often = speed / c.node_walls[n].thick;
                own.renewed.iter_mut().for_each(|r| *r *= often);
                own.by = Gap::even(comes);
            } else {
                let (often, by) = self.upstream(n, speeds[n]);
                own.renewed.iter_mut().for_each(|r| *r *= often);
                own.by = by;
            }
            let thick = c.node_walls[n].thick;
            self.gaps[n] = cooled(
                &self.gaps[n],
                self.flowing.melt,
                self.layers,
                thick,
                mould,
                &own,
                seconds,
            );
        }
    }

    /// How often a second the melt at `n` is that of the nodes upstream, and
    /// their layers.
    fn upstream(&self, n: usize, speed: DVec3) -> (f64, Gap) {
        let none = (0.0, Gap::even(0.0));
        let size = speed.length();
        if size == 0.0 {
            return none;
        }
        let way = speed / size;
        let here = self.cavity.at[n];
        let (mut all, mut near) = (0.0, 0.0);
        let mut by = Gap::even(0.0);
        for m in self.cavity.beside(n) {
            let m = *m as usize;
            if m == n || !self.full[m] {
                continue;
            }
            let back = here - self.cavity.at[m];
            let far = back.length();
            // Two bodies that touch have nodes at one place: what is in the
            // one comes into the other.
            let least = 0.05 * self.cavity.node_walls[n].thick;
            let along = if far < least { least } else { back.dot(way) };
            // Those the flow comes from most straight.
            let share = (along / far.max(least)).max(0.0).powi(6);
            if share < 1e-3 {
                continue;
            }
            all += share;
            near += share / along;
            for (a, b) in by.0.iter_mut().zip(&self.gaps[m].0) {
                *a += share * b;
            }
        }
        if all == 0.0 {
            return none;
        }
        by.0.iter_mut().for_each(|t| *t /= all);
        (size * near / all, by)
    }

    /// The mean temperature of what flows past `n`: what the front brings.
    pub fn brings(&self, n: usize, slope: f64) -> f64 {
        let thick = self.cavity.node_walls[n].thick;
        let gap = &self.gaps[n];
        let t = Through::new(self.flowing, self.layers, gap, self.pressure[n], thick);
        if t.is_shut() || !slope.is_finite() {
            return gap.mean(self.layers);
        }
        let (speeds, _) = t.profile(slope);
        let own = (0..crate::LAYERS).map(|i| self.layers.width(i) * speeds[i] * gap.0[i]);
        own.sum()
    }
}
