// SPDX-License-Identifier: AGPL-3.0-or-later
//! Filling (docs/design/moulding.md, "The front"): at each step the pressure
//! in what is full, then the front goes on by what flowed into it. The
//! volume that came in is in the part to the last digits.

use crate::cavity::Cavity;
use crate::gap::{Gap, Mould};
use crate::melt::{Flowing, Melt};
use crate::walls::{Drive, Walls};
use crate::MouldError;
use glam::DVec3;

/// How a part is filled.
#[derive(Clone, Debug)]
pub struct Process {
    /// The melt as it comes in, K.
    pub melt: f64,
    /// The mould, K.
    pub mould: f64,
    /// What heat passes from the plastic to the mould, mW/(mm²·K); `None`:
    /// the skin is as cold as the mould.
    pub film: Option<f64>,
    /// mm³/s, all gates together.
    pub flow: f64,
    /// What the machine can press with, MPa at the gates.
    pub most: f64,
    /// So much of the volume is filled at the given flow; from then on the
    /// pressure stays as it was.
    pub switch: f64,
    /// The way the mould opens.
    pub opens: DVec3,
    /// How many states are kept on the way, evenly over the volume.
    pub pictures: usize,
}

/// One moment of the filling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// s.
    pub at: f64,
    /// How much of the part is full, 0 to 1.
    pub full: f64,
    /// At the gates, MPa.
    pub pressure: f64,
    /// That holds the mould shut, N.
    pub force: f64,
    /// mm³/s.
    pub flow: f64,
}

/// What a filling came to.
#[derive(Clone, Debug)]
pub struct Filling {
    /// When the front passed each node, s; infinite where it never came.
    pub arrival: Vec<f64>,
    /// In front of each node when most of the flow still ran: at the
    /// switch-over, or at the end when it did not come that far. MPa.
    pub pressure: Vec<f64>,
    /// The mean over the wall at the end, K; the mould where nothing came.
    pub mean: Vec<f64>,
    /// Of the melt as the front brought it, K.
    pub front: Vec<f64>,
    /// How much of the wall is frozen at the end, 0 to 1.
    pub frozen: Vec<f64>,
    pub moments: Vec<Moment>,
    /// States on the way, the end last: s, and the pressure at each node, MPa.
    pub states: Vec<(f64, Vec<f64>)>,
    /// How much of the volume is full at the end, 0 to 1.
    pub full: f64,
    /// It ran out of pressure and went on with less flow.
    pub ran_out: bool,
    /// The layers at each node at the end, and the pressures.
    pub gaps: Vec<Gap>,
    pub last: Vec<f64>,
    pub(crate) gates: Vec<u32>,
}

impl Filling {
    /// When it ended, s.
    pub fn time(&self) -> f64 {
        self.moments.last().map_or(0.0, |m| m.at)
    }

    /// The highest pressure at the gates, MPa.
    pub fn most_pressure(&self) -> f64 {
        kangal_field::largest(self.moments.iter().map(|m| m.pressure))
    }

    /// The largest force that holds the mould shut, N.
    pub fn most_force(&self) -> f64 {
        kangal_field::largest(self.moments.iter().map(|m| m.force))
    }

    /// Is nothing left empty?
    pub fn is_full(&self) -> bool {
        self.full > 1.0 - 1e-6
    }
}

/// So much of the front is full after a step.
const QUANTILE: f64 = 0.3;
/// A step is at most this part of the whole filling.
const LONGEST: f64 = 1.0 / 80.0;
/// A filling that has less than this part of its flow left stands still.
const STANDS: f64 = 0.01;
fn check(process: &Process, melt: &Melt) -> Result<(), MouldError> {
    let positive = |v: f64, what| match v > 0.0 && v.is_finite() {
        true => Ok(()),
        false => Err(MouldError::Value(what)),
    };
    positive(process.melt, "the temperature of the melt")?;
    positive(process.mould, "the temperature of the mould")?;
    positive(process.flow, "the flow")?;
    positive(process.most, "the highest pressure")?;
    positive(process.film.unwrap_or(1.0), "the contact with the mould")?;
    if !(process.switch > 0.0 && process.switch <= 1.0) {
        return Err(MouldError::Value("the switch-over"));
    }
    match process.melt > melt.freezes {
        true => Ok(()),
        false => Err(MouldError::Frozen),
    }
}

/// Fills `cavity` from `gates` (nodes; all have one pressure). `told` hears
/// how much is full.
pub fn fill(
    cavity: &Cavity,
    melt: &Melt,
    process: &Process,
    gates: &[u32],
    told: &mut dyn FnMut(f64),
    stopped: &dyn Fn() -> bool,
) -> Result<Filling, MouldError> {
    melt.check()?;
    check(process, melt)?;
    let real = |n: &u32| (*n as usize) < cavity.nodes() && cavity.room[*n as usize] > 0.0;
    let mut gates: Vec<u32> = gates.iter().copied().filter(real).collect();
    gates.sort_unstable();
    gates.dedup();
    if gates.is_empty() {
        return Err(MouldError::NoGate);
    }
    let flowing = melt.flowing();
    let mut run = Run::new(cavity, &flowing, process, gates);
    while run.step(stopped)? {
        told(run.part_full());
    }
    Ok(run.done())
}

/// A filling under way.
struct Run<'a> {
    walls: Walls<'a>,
    process: &'a Process,
    gates: Vec<u32>,
    mould: Mould,
    /// How much of the room of each node is full, mm³.
    has: Vec<f64>,
    arrival: Vec<f64>,
    front: Vec<f64>,
    volume: f64,
    /// mm³ that came in.
    came: f64,
    time: f64,
    moments: Vec<Moment>,
    states: Vec<(f64, Vec<f64>)>,
    /// The pressure held since the switch-over.
    held: Option<f64>,
    kept: Option<Vec<f64>>,
    ran_out: bool,
    ended: bool,
}

impl<'a> Run<'a> {
    fn new(
        cavity: &'a Cavity,
        flowing: &'a Flowing<'a>,
        process: &'a Process,
        gates: Vec<u32>,
    ) -> Run<'a> {
        let mut walls = Walls::new(cavity, flowing, Gap::even(process.melt));
        let mut has = vec![0.0; cavity.nodes()];
        let mut arrival = vec![f64::INFINITY; cavity.nodes()];
        let mut front = vec![process.mould; cavity.nodes()];
        let mut came = 0.0;
        // The first melt lies in the gates.
        for n in &gates {
            let n = *n as usize;
            has[n] = cavity.room[n];
            came += has[n];
            walls.full[n] = true;
            arrival[n] = 0.0;
            front[n] = process.melt;
        }
        Run {
            walls,
            process,
            gates,
            mould: Mould {
                kelvin: process.mould,
                film: process.film.unwrap_or(f64::INFINITY),
            },
            has,
            arrival,
            front,
            volume: cavity.volume(),
            came,
            time: came / process.flow,
            moments: Vec::new(),
            states: Vec::new(),
            held: None,
            kept: None,
            ran_out: false,
            ended: false,
        }
    }

    fn part_full(&self) -> f64 {
        (self.came / self.volume).min(1.0)
    }

    /// The nodes the melt stands before, with what flows into each, mm³/s.
    fn at_front(&self) -> Vec<(usize, f64)> {
        let w = &self.walls;
        let mut out = Vec::new();
        for n in 0..w.full.len() {
            if w.full[n] || w.cavity.room[n] == 0.0 {
                continue;
            }
            let near = w.cavity.beside(n).iter().any(|m| w.full[*m as usize]);
            if near {
                out.push((n, w.equations.inflow(n, &w.pressure)));
            }
        }
        out
    }

    /// Presses as the machine does now; the pressure at the gates and the
    /// flow.
    fn press(&mut self, stopped: &dyn Fn() -> bool) -> Result<Option<(f64, f64)>, MouldError> {
        let q = self.process.flow;
        let thick = self.walls.cavity.node_walls[self.gates[0] as usize].thick;
        let first = q / (thick * thick);
        if let Some(p) = self.held {
            return self
                .walls
                .press(&self.gates, Drive::Pressure(p), first, stopped);
        }
        let most = self.process.most;
        if self.ran_out {
            let drive = Drive::Pressure(most);
            let found = self.walls.press(&self.gates, drive, first, stopped)?;
            // Past a narrow place it may do with less again.
            if found.is_none_or(|(_, flow)| flow <= q) {
                return Ok(found);
            }
        }
        let found = self
            .walls
            .press(&self.gates, Drive::Flow(q), first, stopped)?;
        match found {
            Some((p, _)) if p > most => {
                self.ran_out = true;
                self.walls
                    .press(&self.gates, Drive::Pressure(most), first, stopped)
            }
            found => Ok(found),
        }
    }

    /// One step; false when it is over.
    fn step(&mut self, stopped: &dyn Fn() -> bool) -> Result<bool, MouldError> {
        if self.ended
            || self
                .walls
                .full
                .iter()
                .zip(&self.walls.cavity.room)
                .all(|(f, r)| *f || *r == 0.0)
        {
            return Ok(false);
        }
        if self.volume - self.came <= 1e-9 * self.volume {
            self.close();
            return Ok(false);
        }
        let Some((pressure, flow)) = self.press(stopped)? else {
            self.ended = true;
            return Ok(false);
        };
        let force = self
            .walls
            .cavity
            .force(&self.walls.pressure, self.process.opens);
        self.moments.push(Moment {
            at: self.time,
            full: self.part_full(),
            pressure,
            force,
            flow,
        });
        let next = (self.states.len() + 1) as f64 / (self.process.pictures + 1) as f64;
        if self.states.len() < self.process.pictures && self.part_full() >= next {
            self.states.push((self.time, self.walls.pressure.clone()));
        }
        if flow < STANDS * self.process.flow {
            self.ended = true;
            return Ok(false);
        }
        let mut front = self.at_front();
        // On flat tetrahedra a node can seem to give back a little.
        let into: f64 = front.iter().map(|f| f.1.max(0.0)).sum();
        if !(into > 0.0) {
            self.ended = true;
            return Ok(false);
        }
        front
            .iter_mut()
            .for_each(|f| f.1 = f.1.max(0.0) * flow / into);
        let seconds = self.seconds(&front, flow);
        self.walls
            .warm_up(&self.gates, self.process.melt, self.mould, seconds);
        self.go_on(&front, flow, seconds);
        if self.held.is_none() && self.part_full() >= self.process.switch {
            self.held = Some(pressure);
            self.kept = Some(self.walls.pressure.clone());
        }
        Ok(true)
    }

    /// Only what sums lose in their last digits is left: it counts as full.
    fn close(&mut self) {
        for n in 0..self.has.len() {
            let room = self.walls.cavity.room[n];
            if room == 0.0 || self.walls.full[n] {
                continue;
            }
            if self.arrival[n].is_infinite() {
                self.arrival[n] = self.time;
                self.front[n] = self.brought_to(n);
            }
            self.has[n] = room;
            self.walls.gaps[n] = Gap::even(self.front[n]);
            self.walls.full[n] = true;
        }
        self.came = self.volume;
    }

    /// How long the next step is: until a share of the front is full.
    fn seconds(&self, front: &[(usize, f64)], flow: f64) -> f64 {
        let lacks = |n: usize| self.walls.cavity.room[n] - self.has[n];
        let mut until: Vec<(f64, f64)> = front
            .iter()
            .filter(|f| f.1 > 0.0)
            .map(|(n, q)| (lacks(*n) / q, *q))
            .collect();
        until.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut sum = 0.0;
        let own = until.iter().find(|u| {
            sum += u.1;
            sum >= QUANTILE * flow
        });
        let left = (self.volume - self.came).max(0.0) / flow;
        let longest = LONGEST * (self.volume / self.process.flow).max(self.time);
        own.map_or(longest, |u| u.0)
            .min(longest)
            .min(left.max(1e-12))
    }

    /// Moves the front on by what flows into it in `seconds`.
    fn go_on(&mut self, front: &[(usize, f64)], flow: f64, seconds: f64) {
        let c = self.walls.cavity;
        let mut comes: Vec<(usize, f64)> = front.iter().map(|(n, q)| (*n, q * seconds)).collect();
        self.came += flow * seconds;
        let mut filled = Vec::new();
        let mut more = vec![0.0; 0];
        // What is too much for a node goes on to those behind it.
        for _ in 0..200 {
            let mut over: Vec<(usize, f64)> = Vec::new();
            for (n, v) in comes {
                let (before, room) = (self.has[n], c.room[n]);
                let after = (before + v).min(room);
                let half = 0.5 * room;
                if before < half && after >= half {
                    let part = if v > 0.0 { (half - before) / v } else { 0.0 };
                    self.arrival[n] = self.time + seconds * part.min(1.0);
                    self.front[n] = self.brought_to(n);
                }
                self.has[n] = after;
                if after >= room * (1.0 - 1e-9) && !self.walls.full[n] {
                    self.has[n] = room;
                    filled.push(n);
                }
                let rest = before + v - after;
                if rest > 0.0 {
                    over.push((n, rest));
                }
            }
            if over.is_empty() {
                break;
            }
            let lacks = |s: &Self, n: usize| c.room[n] - s.has[n];
            more.clear();
            more.resize(c.nodes(), 0.0);
            let mut lost = 0.0;
            for (n, v) in over {
                let empty = |m: &&u32| lacks(self, **m as usize) > 1e-9 * c.room[**m as usize];
                let to: Vec<usize> = c
                    .beside(n)
                    .iter()
                    .filter(empty)
                    .map(|m| *m as usize)
                    .collect();
                let all: f64 = to.iter().map(|m| lacks(self, *m)).sum();
                match all > 0.0 {
                    true => to
                        .iter()
                        .for_each(|m| more[*m] += v * lacks(self, *m) / all),
                    false => lost += v,
                }
            }
            // Shut in on all sides: it goes to the rest of the front.
            if lost > 0.0 {
                let to: Vec<usize> = front
                    .iter()
                    .map(|f| f.0)
                    .filter(|n| lacks(self, *n) > 1e-9 * c.room[*n])
                    .collect();
                let all: f64 = to.iter().map(|n| lacks(self, *n)).sum();
                match all > 0.0 {
                    true => to
                        .iter()
                        .for_each(|n| more[*n] += lost * lacks(self, *n) / all),
                    // Nothing is left to fill beside the front.
                    false => self.came -= lost,
                }
            }
            comes = (more.iter().copied().enumerate())
                .filter(|m| m.1 > 0.0)
                .collect();
            if comes.is_empty() {
                break;
            }
        }
        self.time += seconds;
        for n in filled {
            self.walls.full[n] = true;
            let brought = match self.front[n] > 0.0 && self.arrival[n].is_finite() {
                true => self.front[n],
                false => self.brought_to(n),
            };
            self.walls.gaps[n] = Gap::even(brought);
        }
    }

    /// The temperature of the melt the front brings to `n`, K: the core of
    /// what flows turns out to the walls there.
    fn brought_to(&self, n: usize) -> f64 {
        let w = &self.walls;
        let (mut sum, mut all) = (0.0, 0.0);
        for m in w.cavity.beside(n) {
            let m = *m as usize;
            // One that was just reached passes on what it got.
            let own = match (w.full[m], self.arrival[m].is_finite()) {
                (true, _) => {
                    let own = w.cavity.around[m].iter().map(|e| *e as usize);
                    let flows = own.filter(|e| w.speeds[*e] != DVec3::ZERO);
                    let steep = flows.map(|e| w.slopes[e]).max_by(f64::total_cmp);
                    w.brings(m, steep.unwrap_or(f64::NEG_INFINITY))
                }
                (false, true) => self.front[m],
                _ => continue,
            };
            let share = w.pressure[m].max(0.0) + 1e-9;
            sum += share * own;
            all += share;
        }
        if all > 0.0 {
            sum / all
        } else {
            self.process.melt
        }
    }

    fn done(mut self) -> Filling {
        let full = self.part_full();
        let layers = &self.walls.layers;
        let freezes = self.walls.flowing.melt.freezes;
        // The end itself, with the pressure that stood last.
        if let Some(last) = self.moments.last().copied() {
            if self.time > last.at {
                self.moments.push(Moment {
                    at: self.time,
                    full,
                    ..last
                });
            }
        }
        let has = |n: usize| self.walls.full[n];
        let nodes = 0..self.walls.full.len();
        let of = |value: &dyn Fn(usize) -> f64, else_: f64| -> Vec<f64> {
            let own = |n| if has(n) { value(n) } else { else_ };
            nodes.clone().map(own).collect()
        };
        let mean = of(&|n| self.walls.gaps[n].mean(layers), self.process.mould);
        let frozen = of(&|n| self.walls.gaps[n].frozen(layers, freezes), 0.0);
        let last = std::mem::take(&mut self.walls.pressure);
        self.states.push((self.time, last.clone()));
        Filling {
            arrival: self.arrival,
            pressure: self.kept.unwrap_or_else(|| last.clone()),
            mean,
            front: self.front,
            frozen,
            moments: self.moments,
            states: self.states,
            full,
            ran_out: self.ran_out,
            gaps: self.walls.gaps,
            last,
            gates: self.gates,
        }
    }
}
