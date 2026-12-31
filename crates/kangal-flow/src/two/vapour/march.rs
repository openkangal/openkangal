// SPDX-License-Identifier: AGPL-3.0-or-later
//! Follows liquid and vapour over the time until the flow stands.

use super::super::advect::Passed;
use super::super::boxes::Boxes;
use super::super::momentum::{Carrier, Rubs};
use super::super::pressure::{Pusher, Pushes};
use super::super::rims::Rim;
use super::super::run::outflow;
use super::super::state::{Room, State};
use super::super::wet;
use super::case::{Cavity, Passage, Rounds};
use super::rate::Rate;
use super::result::{CavityFlow, CavityPoint, Through};
use super::stirred::Eddies;
use crate::linear::Pattern;
use crate::parallel;
use crate::scheme::Cells;
use crate::{FlowError, Mesh, Place};
use glam::DVec3;
use std::collections::BTreeMap;

const GROWS: f64 = 1.1;
const MOST_STEPS: usize = 2_000_000;
/// Fillings of the room before anything is judged.
const FIRST: f64 = 2.0;
/// Points kept of the way there.
const POINTS: usize = 400;

/// Computes the flow of `case` through the cells of `mesh`. `told`: the part done.
pub fn solve_cavity(
    mesh: &Mesh,
    case: &Cavity,
    rounds: &Rounds,
    stopped: &dyn Fn() -> bool,
    told: &mut dyn FnMut(f64),
) -> Result<CavityFlow, FlowError> {
    case.check(mesh, rounds)?;
    let two = case.two();
    let cells = Cells::fluid(mesh);
    let room = Room {
        rims: rims(mesh, case),
        zero: DVec3::ZERO,
        boxes: Boxes::new(mesh),
        cells,
        case: &two,
    };
    let n = room.cells.count();
    let pressures = (case.ends.iter()).filter_map(|e| match e.1 {
        Passage::Pressure(p) => Some(p),
        Passage::Flow(_) => None,
    });
    let known = pressures.chain(Some(case.boils).filter(|p| p.is_finite()));
    let (low, high) = known.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| {
        (l.min(p), h.max(p))
    });
    let rate = Rate {
        bubbles: case.bubbles,
        boils: case.boils,
        liquid: two.liquid.density,
        vapour: two.gas.density,
        range: (high - low).max(1.0),
    };
    let pairs = room.cells.faces.iter().map(|f| (f.from, f.to));
    let pattern = Pattern::new(n, pairs);
    let mut march = March {
        carrier: Carrier::new(&room, &pattern),
        pusher: Pusher::new(&pattern),
        eddies: case.eddies.map(|most| Eddies::new(&room, most)),
        rate,
        room: &room,
    };
    let mut s = State::new(&room, vec![1.0; n]);
    s.planes = vec![None; n];
    s.pressure.fill(high);
    let volume: f64 = room.cells.volume.iter().sum();
    let least = room
        .cells
        .volume
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min);
    // The first step moves nothing yet: by the speed the pressures could give.
    let could = (2.0 * (high - low) / two.liquid.density).sqrt().max(1e-6);
    let mut step = 0.01 * least.cbrt() / could;
    let mut mean = Mean::new(&room);
    let mut history: Vec<CavityPoint> = Vec::new();
    let (mut filled, mut steps, mut before) = (0.0, 0, None);
    let mut stands = false;
    while filled < rounds.most {
        if stopped() {
            return Err(FlowError::Stopped);
        }
        let worst = outflow(&room, &s);
        step = (step * GROWS).min(rounds.courant / worst.max(f64::MIN_POSITIVE));
        march.step(&mut s, step)?;
        steps += 1;
        let fastest = s.fastest();
        if !fastest.is_finite() || fastest > 1e3 * could.max(1.0) || steps >= MOST_STEPS {
            return Err(FlowError::Diverged(steps));
        }
        let enters = march.enters(&s);
        let vapour = march.vapour(&s);
        history.push(CavityPoint {
            time: s.time,
            mass: enters,
            vapour,
        });
        filled += enters / two.liquid.density * step / volume;
        mean.add(&room, &s, enters, step);
        told(filled / rounds.most);
        // One filling over: is the next like the last?
        if filled >= FIRST + mean.count as f64 {
            let own = mean.done();
            let now = (own.mass, own.vapour);
            if let Some((mass, vapour)) = before.replace(now) {
                let near = |a: f64, b: f64, by: f64| (a - b).abs() <= rounds.still * by;
                let some = 1e-3 * volume;
                if near(now.0, mass, mass) && near(now.1, vapour, 10.0 * vapour.max(some)) {
                    stands = true;
                    break;
                }
            }
            mean.start();
        } else if filled < FIRST {
            mean.restart();
        }
    }
    let last = mean.told();
    let from = history.len() - last.steps.min(history.len());
    let own = &history[from..];
    let swings = own.iter().map(|p| (p.mass - last.mass).abs());
    let swings = swings.fold(0.0, kangal_field::larger) / last.mass.abs().max(f64::MIN_POSITIVE);
    let every = history.len().div_ceil(POINTS).max(1);
    let kept = history.iter().copied().rev().step_by(every);
    let mut kept: Vec<CavityPoint> = kept.collect();
    kept.reverse();
    Ok(CavityFlow {
        volume: last.vapour,
        velocity: last.velocity,
        pressure: last.pressure,
        vapour: last
            .share
            .iter()
            .map(|v| (1.0 - v).clamp(0.0, 1.0))
            .collect(),
        at_walls: last.at_walls,
        shear: last.shear,
        through: (last.through.into_iter())
            .map(|(place, mass)| Through { place, mass })
            .collect(),
        history: kept,
        stands,
        swings,
        steps,
    })
}

fn rims(mesh: &Mesh, case: &Cavity) -> Vec<Rim> {
    let mut areas: BTreeMap<Place, f64> = BTreeMap::new();
    for b in &mesh.bounds {
        *areas.entry(b.place).or_default() += b.area.length();
    }
    (mesh.bounds.iter())
        .map(|b| {
            let end = case.ends.iter().rev().find(|e| e.0 == b.place);
            match end.map(|e| e.1) {
                Some(Passage::Pressure(pressure)) => Rim::Open {
                    pressure,
                    liquid: 1.0,
                },
                Some(Passage::Flow(volume)) => Rim::Passes {
                    speed: volume / areas[&b.place],
                    liquid: 1.0,
                    from: 0.0,
                    to: f64::INFINITY,
                },
                None if case.sticks && matches!(b.place, Place::Wall(_)) => Rim::Sticks,
                None => Rim::Slides,
            }
        })
        .collect()
}

struct March<'a> {
    room: &'a Room<'a>,
    carrier: Carrier,
    pusher: Pusher,
    eddies: Option<Eddies>,
    rate: Rate,
}

impl March<'_> {
    fn step(&mut self, s: &mut State, step: f64) -> Result<(), FlowError> {
        let room = self.room;
        let passed = self.passed(s, step);
        let density = parallel::collect(s.share.len(), 4, |c| room.density(passed.share[c]));
        let slopes = self.carrier.slopes(room, s);
        let carried = (self.carrier).carried(room, s, &slopes, &passed, &density, step);
        let rubs = match &self.eddies {
            Some(e) => e.rubs(room, s, &passed.share, &slopes),
            None => Rubs::even(room, &passed.share),
        };
        let velocity = (self.carrier).rubbed(room, &rubs, &slopes, &density, carried, step);
        s.time += step;
        s.share = passed.share;
        s.density = density;
        let rate = &self.rate;
        let share = s.share.clone();
        let grows = |c: usize, p: f64| rate.grows(1.0 - share[c], p, step);
        let by = Pushes {
            velocity: &velocity,
            slopes: &slopes,
            time: s.time,
            step,
            tension: None,
            grows: Some(&grows),
            straight: false,
        };
        self.pusher.push(room, s, &by)
    }

    /// Liquid goes on with the flow, and turns into vapour where the volume grew.
    fn passed(&self, s: &State, step: f64) -> Passed {
        let cells = &self.room.cells;
        let share = |c: u32| s.share[c as usize];
        let faces: Vec<f64> = parallel::collect(cells.faces.len(), 6, |f| {
            let q = s.through[f] * step;
            q * share(if q >= 0.0 {
                cells.faces[f].from
            } else {
                cells.faces[f].to
            })
        });
        let bounds: Vec<f64> = (0..cells.bounds.len())
            .map(|k| {
                let q = s.out[k] * step;
                q * match q > 0.0 {
                    true => share(cells.bounds[k].cell),
                    false => self.room.rims[k].liquid(),
                }
            })
            .collect();
        let (l, v) = (self.rate.liquid, self.rate.vapour);
        // Of a cubic metre that is gained so much liquid is lost.
        let lost = 1.0 / l / (1.0 / v - 1.0 / l);
        let after = parallel::collect(cells.count(), 60, |c| {
            let (mut liquid, mut all) = (0.0, 0.0);
            for (f, second) in cells.skin.faces(c) {
                let sign = if second { -1.0 } else { 1.0 };
                liquid += sign * faces[f];
                all += sign * s.through[f] * step;
            }
            for k in cells.skin.bounds(c) {
                liquid += bounds[k];
                all += s.out[k] * step;
            }
            let now = s.share[c] - (liquid + lost * all) / cells.volume[c];
            now.clamp(0.0, 1.0)
        });
        Passed {
            faces,
            bounds,
            share: after,
        }
    }

    /// All that comes in, kg/s.
    fn enters(&self, s: &State) -> f64 {
        let own = s.out.iter().zip(&self.room.rims);
        own.map(|(q, r)| (-q).max(0.0) * self.room.density(r.liquid()))
            .sum()
    }

    /// m³ in the room.
    fn vapour(&self, s: &State) -> f64 {
        let own = s.share.iter().zip(self.room.cells.volume);
        own.map(|(a, v)| (1.0 - a) * v).sum()
    }
}

/// A mean over one filling of the room.
#[derive(Clone, Default)]
struct Sums {
    time: f64,
    steps: usize,
    mass: f64,
    vapour: f64,
    velocity: Vec<DVec3>,
    pressure: Vec<f64>,
    share: Vec<f64>,
    at_walls: Vec<f64>,
    shear: Vec<DVec3>,
    through: BTreeMap<Place, f64>,
}

struct Mean {
    now: Sums,
    last: Option<Sums>,
    /// Whole fillings behind the first ones.
    count: usize,
}

impl Mean {
    fn new(room: &Room) -> Mean {
        let mut out = Mean {
            now: Sums::default(),
            last: None,
            count: 1,
        };
        out.now.velocity = vec![DVec3::ZERO; room.cells.count()];
        out.now.pressure = vec![0.0; room.cells.count()];
        out.now.share = vec![0.0; room.cells.count()];
        out.now.at_walls = vec![0.0; room.rims.len()];
        out.now.shear = vec![DVec3::ZERO; room.rims.len()];
        out
    }

    fn restart(&mut self) {
        let n = &mut self.now;
        (n.time, n.steps, n.mass, n.vapour) = (0.0, 0, 0.0, 0.0);
        n.velocity.fill(DVec3::ZERO);
        n.shear.fill(DVec3::ZERO);
        for v in [&mut n.pressure, &mut n.share, &mut n.at_walls] {
            v.fill(0.0);
        }
        n.through.clear();
    }

    fn start(&mut self) {
        self.count += 1;
        self.restart();
    }

    fn add(&mut self, room: &Room, s: &State, mass: f64, step: f64) {
        let n = &mut self.now;
        n.time += step;
        n.steps += 1;
        n.mass += mass * step;
        for (sum, v) in n.velocity.iter_mut().zip(&s.velocity) {
            *sum += *v * step;
        }
        for (sum, v) in n.pressure.iter_mut().zip(&s.pressure) {
            *sum += v * step;
        }
        for (sum, v) in n.share.iter_mut().zip(&s.share) {
            *sum += v * step;
        }
        let gone = s.share.iter().zip(room.cells.volume);
        n.vapour += step * gone.map(|(a, v)| (1.0 - a) * v).sum::<f64>();
        for (sum, v) in n.at_walls.iter_mut().zip(wet::pressures(room, s)) {
            *sum += v * step;
        }
        for (sum, v) in n.shear.iter_mut().zip(wet::shears(room, s)) {
            *sum += v * step;
        }
        for (k, b) in room.cells.bounds.iter().enumerate() {
            if !matches!(room.rims[k], Rim::Open { .. } | Rim::Passes { .. }) {
                continue;
            }
            let part = match s.out[k] > 0.0 {
                true => s.share[b.cell as usize],
                false => room.rims[k].liquid(),
            };
            let own = n.through.entry(b.place).or_default();
            *own -= s.out[k] * room.density(part) * step;
        }
    }

    /// Ends the filling.
    fn done(&mut self) -> &Sums {
        let mut own = self.now.clone();
        own.divide();
        self.last.insert(own)
    }

    /// The last whole filling, or what there is of one.
    fn told(self) -> Sums {
        self.last.unwrap_or_else(|| {
            let mut own = self.now;
            own.divide();
            own
        })
    }
}

impl Sums {
    fn divide(&mut self) {
        let by = 1.0 / self.time.max(f64::MIN_POSITIVE);
        self.mass *= by;
        self.vapour *= by;
        self.velocity.iter_mut().for_each(|v| *v *= by);
        self.shear.iter_mut().for_each(|v| *v *= by);
        for of in [&mut self.pressure, &mut self.share, &mut self.at_walls] {
            of.iter_mut().for_each(|v| *v *= by);
        }
        self.through.values_mut().for_each(|v| *v *= by);
    }
}
