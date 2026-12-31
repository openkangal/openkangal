// SPDX-License-Identifier: AGPL-3.0-or-later
//! After the filling (docs/design/moulding.md, "Packing and cooling"): more
//! melt is pressed in while the part shrinks, until the gate is frozen; then
//! every place keeps what it has. What is missing at room temperature is the
//! shrinkage.

use crate::cavity::Cavity;
use crate::fill::{Filling, Process};
use crate::gap::{Gap, Mould};
use crate::melt::Melt;
use crate::volume::Volume;
use crate::walls::{each, Walls};
use crate::MouldError;
use std::f64::consts::PI;

/// How a part is packed and cooled.
#[derive(Clone, Debug)]
pub struct Packing {
    /// Pairs of seconds after the filling and MPa at the gates, by rising
    /// time; straight between them. After the last one the gate is let go.
    pub course: Vec<[f64; 2]>,
    /// The part is firm enough to be pushed out, K.
    pub ejects: f64,
    /// Where it lies afterwards, K.
    pub room: f64,
}

/// What packing and cooling came to.
#[derive(Clone, Debug)]
pub struct Packed {
    /// By how much of its volume each node is smaller than the mould once the
    /// part is as cold as the room.
    pub shrinks: Vec<f64>,
    /// How deep the skin may fall in at each node, mm.
    pub sinks: Vec<f64>,
    /// When the middle of the wall is firm, s after the start; infinite where
    /// it was not waited for.
    pub firm: Vec<f64>,
    /// When the gates were frozen, s after the start; `None`: the pressure
    /// was let go before.
    pub gate_frozen: Option<f64>,
    /// g.
    pub mass: f64,
    /// Pairs of time (s) and the highest pressure in the part, MPa.
    pub pressures: Vec<[f64; 2]>,
    /// The time from the start of the filling until all is firm, s.
    pub time: f64,
}

/// Steps while it is packed, and how much longer each one after is.
const STEPS: f64 = 40.0;
const GROWS: f64 = 1.12;
const ROUNDS: usize = 12;
/// MPa.
const SETTLED: f64 = 0.02;
/// How many thicknesses around a place count for a sink.
const AROUND: f64 = 4.0;
const MOST_AROUND: usize = 1500;

/// The time until the middle of a wall `thick` mm across is as cold as
/// `ejects`, s: the first term of the series for a slab.
pub fn cooling_time(melt: &Melt, thick: f64, from: f64, mould: f64, ejects: f64) -> f64 {
    let spreads = melt.conductivity / melt.capacity;
    let left = (ejects - mould) / (from - mould);
    match left > 0.0 {
        true => (thick * thick / (PI * PI * spreads) * (4.0 / PI / left).ln()).max(0.0),
        // It never gets colder than the mould.
        false => f64::INFINITY,
    }
}

impl Packing {
    fn at(&self, time: f64) -> Option<f64> {
        let last = self.course.last()?;
        if time > last[0] {
            return None;
        }
        let next = self.course.partition_point(|p| p[0] < time);
        let after = self.course.get(next)?;
        let Some(before) = next.checked_sub(1).map(|i| self.course[i]) else {
            return Some(after[1]);
        };
        let part = (time - before[0]) / (after[0] - before[0]);
        Some(before[1] + part * (after[1] - before[1]))
    }

    fn check(&self, process: &Process) -> Result<(), MouldError> {
        let rising = self.course.windows(2).all(|w| w[1][0] > w[0][0]);
        let real =
            |p: &[f64; 2]| p[0] >= 0.0 && p[1] >= 0.0 && p[0].is_finite() && p[1].is_finite();
        if self.course.is_empty() || !rising || !self.course.iter().all(real) {
            return Err(MouldError::Value("the packing pressure over time"));
        }
        match self.ejects > process.mould && self.ejects < process.melt {
            true => Ok(()),
            false => Err(MouldError::Value(
                "the temperature at which the part is pushed out (it lies between those of the \
                 mould and of the melt)",
            )),
        }
    }
}

/// Packs and cools what `filling` filled; it has to be full.
#[allow(clippy::too_many_arguments)]
pub fn pack(
    cavity: &Cavity,
    melt: &Melt,
    volume: &Volume,
    process: &Process,
    packing: &Packing,
    filling: &Filling,
    told: &mut dyn FnMut(f64),
    stopped: &dyn Fn() -> bool,
) -> Result<Packed, MouldError> {
    melt.check()?;
    packing.check(process)?;
    if !filling.is_full() {
        return Err(MouldError::Value("packing a part that is not full"));
    }
    let flowing = melt.flowing();
    let mut walls = Walls::new(cavity, &flowing, Gap::even(process.melt));
    walls.gaps.clone_from(&filling.gaps);
    walls.pressure.clone_from(&filling.last);
    for (f, r) in walls.full.iter_mut().zip(&cavity.room) {
        *f = *r > 0.0;
    }
    let mut run = Run::new(walls, volume, process, packing, filling);
    let lasts = packing.course.last().map_or(0.0, |p| p[0]);
    let thickest = kangal_field::largest(cavity.node_walls.iter().map(|w| w.thick));
    let mould = process.mould;
    let slowest = cooling_time(melt, thickest, process.melt, mould, packing.ejects);
    let mut dt = (lasts / STEPS).max(slowest / 2000.0);
    // A contact that passes little cools slower than the closed form says.
    let end = 20.0 * slowest.max(lasts);
    let mut time = 0.0;
    while time < lasts || !run.is_firm() {
        if stopped() {
            return Err(MouldError::Stopped);
        }
        if time > end {
            break;
        }
        // Without a jump over the end of the packing.
        let step = match time < lasts {
            true => dt.min(lasts - time).max(1e-6 * lasts),
            false => dt,
        };
        time += step;
        run.step(time, step, stopped)?;
        if time >= lasts {
            dt = (dt * GROWS).min(slowest / 40.0).max(dt);
        }
        told((time / slowest.max(lasts)).min(1.0));
    }
    Ok(run.done())
}

struct Run<'a> {
    walls: Walls<'a>,
    volume: &'a Volume,
    process: &'a Process,
    packing: &'a Packing,
    gates: &'a [u32],
    is_gate: Vec<bool>,
    mould: Mould,
    /// g/cm³ of the room of each node.
    holds: Vec<f64>,
    /// The mean of all when it began, with which what flows is weighed.
    dense: f64,
    /// Those that came off the mould: no pressure is left in them.
    loose: Vec<bool>,
    firm: Vec<f64>,
    began: f64,
    /// The gates are frozen, whenever that was.
    shut: bool,
    gate_frozen: Option<f64>,
    pressures: Vec<[f64; 2]>,
}

impl<'a> Run<'a> {
    fn new(
        walls: Walls<'a>,
        volume: &'a Volume,
        process: &'a Process,
        packing: &'a Packing,
        filling: &'a Filling,
    ) -> Run<'a> {
        let cavity = walls.cavity;
        let count = cavity.nodes();
        let mut is_gate = vec![false; count];
        filling
            .gates
            .iter()
            .for_each(|n| is_gate[*n as usize] = true);
        let holds: Vec<f64> = each(count, |n| dense(&walls, volume, n, walls.pressure[n]).0);
        let whole: f64 = holds.iter().zip(&cavity.room).map(|(h, r)| h * r).sum();
        Run {
            volume,
            process,
            packing,
            gates: &filling.gates,
            is_gate,
            mould: Mould {
                kelvin: process.mould,
                film: process.film.unwrap_or(f64::INFINITY),
            },
            dense: whole / cavity.volume(),
            holds,
            loose: vec![false; count],
            firm: vec![f64::INFINITY; count],
            began: filling.time(),
            shut: false,
            gate_frozen: None,
            pressures: Vec::new(),
            walls,
        }
    }

    fn is_firm(&self) -> bool {
        let own = self.firm.iter().zip(&self.walls.cavity.room);
        own.filter(|(_, r)| **r > 0.0).all(|(f, _)| f.is_finite())
    }

    /// The pressure at the gates `time` after the filling; `None`: frozen or
    /// shut.
    fn gate(&mut self, time: f64) -> Option<f64> {
        let freezes = self.walls.flowing.melt.freezes;
        let held = self.packing.at(time);
        if !self.shut {
            let mut own = self.gates.iter();
            self.shut = own.all(|n| self.walls.gaps[*n as usize].0[0] <= freezes);
            // Later than the pressure it is no sign that it was held long enough.
            if self.shut && held.is_some() {
                self.gate_frozen = Some(self.began + time);
            }
        }
        // Let go before it froze: melt can come back out.
        (!self.shut).then(|| held.unwrap_or(0.0))
    }

    fn step(
        &mut self,
        time: f64,
        seconds: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), MouldError> {
        let was: Vec<f64> = self.walls.gaps.iter().map(|g| g.0[0]).collect();
        let gate = self.gate(time);
        let fed: &[u32] = if gate.is_some() { self.gates } else { &[] };
        let comes = self.process.melt;
        self.walls.warm_up(fed, comes, self.mould, seconds);
        for (n, before) in was.into_iter().enumerate() {
            let (now, goal) = (self.walls.gaps[n].0[0], self.packing.ejects);
            if now <= goal && self.firm[n].is_infinite() {
                let part = if before > now {
                    (before - goal) / (before - now)
                } else {
                    1.0
                };
                self.firm[n] = self.began + time - seconds * (1.0 - part.clamp(0.0, 1.0));
            }
        }
        self.settle(gate, seconds, stopped)?;
        let most = kangal_field::largest(self.walls.pressure.iter().copied());
        self.pressures.push([self.began + time, most]);
        Ok(())
    }

    /// The pressures at the end of a step: what flows in makes up for what
    /// the melt shrank by.
    fn settle(
        &mut self,
        gate: Option<f64>,
        seconds: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), MouldError> {
        let cavity = self.walls.cavity;
        let count = cavity.nodes();
        let held = |s: &Self, n: usize| gate.is_some() && s.is_gate[n];
        if let Some(p) = gate {
            self.gates
                .iter()
                .for_each(|n| self.walls.pressure[*n as usize] = p);
        }
        let states: Vec<_> = each(cavity.pieces.len(), |e| self.walls.state(e));
        let per = self.dense * seconds;
        let mut most_before = f64::INFINITY;
        for round in 0..ROUNDS {
            let first = 1e-3 * self.process.flow / cavity.volume().powf(2.0 / 3.0);
            self.walls.let_through(&states, first, round);
            let lets = &self.walls.lets;
            self.walls.equations.fill(cavity, |e| Some(lets[e]));
            let own: Vec<(f64, f64)> = each(count, |n| {
                dense(&self.walls, self.volume, n, self.walls.pressure[n])
            });
            let more: Vec<f64> = (0..count)
                .map(|n| cavity.room[n] * own[n].1 / per)
                .collect();
            let given: Vec<f64> = (0..count)
                .map(|n| {
                    let lacks = cavity.room[n] * (self.holds[n] - own[n].0) / per;
                    lacks + more[n] * self.walls.pressure[n]
                })
                .collect();
            let free: Vec<u32> = (0..count)
                .filter(|n| cavity.room[*n] > 0.0 && !held(self, *n) && !self.loose[*n])
                .map(|n| n as u32)
                .collect();
            let before = self.walls.pressure.clone();
            self.walls.equations.solve(
                &free,
                &mut self.walls.pressure,
                Some(&more),
                Some(&given),
                stopped,
            )?;
            for n in 0..count {
                if self.walls.pressure[n] < 0.0 {
                    self.walls.pressure[n] = 0.0;
                    self.loose[n] = true;
                }
            }
            self.walls.speeds = self.walls.flows(&states);
            let moved = before.iter().zip(&self.walls.pressure);
            let most = kangal_field::largest(moved.map(|(a, b)| (a - b).abs()));
            if most < SETTLED || (round > 6 && most >= most_before) {
                break;
            }
            most_before = most;
        }
        // What came in stays: this keeps the mass to the last digits.
        for n in 0..count {
            if cavity.room[n] == 0.0 {
                continue;
            }
            let (full, _) = dense(&self.walls, self.volume, n, self.walls.pressure[n]);
            if held(self, n) {
                self.holds[n] = full;
                continue;
            }
            let into = self.walls.equations.inflow(n, &self.walls.pressure);
            self.holds[n] += per * into / cavity.room[n];
            // Filled up again, it presses against the mould again.
            if self.loose[n] && self.holds[n] >= full {
                self.loose[n] = false;
            }
        }
        Ok(())
    }

    fn done(self) -> Packed {
        let cavity = self.walls.cavity;
        let cold = self.volume.density(self.packing.room, 0.0);
        let there = |n: usize| cavity.room[n] > 0.0;
        let shrinks: Vec<f64> = (0..cavity.nodes())
            .map(|n| {
                if there(n) {
                    1.0 - self.holds[n] / cold
                } else {
                    0.0
                }
            })
            .collect();
        let mass: f64 = self
            .holds
            .iter()
            .zip(&cavity.room)
            .map(|(h, r)| h * r)
            .sum();
        let firm = self.firm.iter().zip(&cavity.room).filter(|f| *f.1 > 0.0);
        Packed {
            sinks: sinks(cavity, &shrinks),
            shrinks,
            time: kangal_field::largest(firm.map(|f| *f.0)),
            firm: self.firm,
            gate_frozen: self.gate_frozen,
            // mm³ in cm³.
            mass: 1e-3 * mass,
            pressures: self.pressures,
        }
    }
}

/// The mean density over the wall at `n` under `pressure`, g/cm³, and how it
/// grows with the pressure.
fn dense(walls: &Walls, volume: &Volume, n: usize, pressure: f64) -> (f64, f64) {
    /// MPa.
    const STEP: f64 = 0.5;
    let l = walls.layers;
    let at = |p: f64| -> f64 {
        let own = (0..crate::LAYERS).map(|i| l.width(i) * volume.density(walls.gaps[n].0[i], p));
        own.sum()
    };
    let here = at(pressure);
    (here, (at(pressure + STEP) - here) / STEP)
}

/// What a place shrinks across its wall more than the wall around it, mm. The
/// skin along the wall is firm by then, so all of it goes inwards, on one
/// side.
fn sinks(cavity: &Cavity, shrinks: &[f64]) -> Vec<f64> {
    let lacks = |n: usize| shrinks[n].max(0.0) * cavity.node_walls[n].thick;
    each(cavity.nodes(), |n| {
        if cavity.room[n] == 0.0 {
            return 0.0;
        }
        let reach = AROUND * cavity.node_walls[n].thick;
        let mut seen = std::collections::HashSet::from([n as u32]);
        let mut open = std::collections::VecDeque::from([n as u32]);
        let mut all = Vec::new();
        while let Some(m) = open.pop_front() {
            all.push(lacks(m as usize));
            if seen.len() > MOST_AROUND {
                continue;
            }
            for k in cavity.beside(m as usize) {
                let near = cavity.at[*k as usize].distance(cavity.at[n]) < reach;
                if near && seen.insert(*k) {
                    open.push_back(*k);
                }
            }
        }
        all.sort_by(f64::total_cmp);
        (lacks(n) - all[all.len() / 2]).max(0.0)
    })
}
