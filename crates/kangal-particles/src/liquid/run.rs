// SPDX-License-Identifier: AGPL-3.0-or-later
//! Follows the liquid, step after step.

use super::held::Way;
use super::inflow::Coming;
use super::kernel::Kernel;
use super::near::{Around, Neighbours, Sides};
use super::rates::{work, Parcels, Rate, Rules};
use super::study::SMOOTH;
use super::{Frame, Now, Outcome, Sample, Seen, Settings, Study};
use crate::error::ParticleError;
use crate::parallel;
use crate::walls::{Ledger, Pose, WallGrid};
use glam::DVec3;

/// Neighbours are looked for this part of the smoothing length farther than
/// they count, and kept for so many steps at most.
const SPARE: f64 = 0.3;
const LONGEST: usize = 100;
/// The user is asked for a stop, and told where it stands, so often.
const TOLD: usize = 10;
/// More steps than this are refused.
const MOST_STEPS: f64 = 2e9;
/// Nearer to a wall than this part of the spacing nothing goes on towards it.
const NEAREST: f64 = 0.2;

/// All parcels, one list for each thing known of them.
#[derive(Clone, Debug, Default)]
struct Parts {
    id: Vec<u32>,
    at: Vec<DVec3>,
    velocity: Vec<DVec3>,
    density: Vec<f64>,
    /// Up to this time one that comes in keeps its speed.
    free_at: Vec<f64>,
}

impl Parts {
    fn add(&mut self, id: u32, at: DVec3, velocity: DVec3, density: f64, free_at: f64) {
        self.id.push(id);
        self.at.push(at);
        self.velocity.push(velocity);
        self.density.push(density);
        self.free_at.push(free_at);
    }

    /// Only those `keep` says, in their order.
    fn retain(&mut self, keep: &[bool]) {
        only(&mut self.id, keep);
        only(&mut self.at, keep);
        only(&mut self.velocity, keep);
        only(&mut self.density, keep);
        only(&mut self.free_at, keep);
    }
}

fn only<T>(list: &mut Vec<T>, keep: &[bool]) {
    let mut own = keep.iter();
    list.retain(|_| *own.next().unwrap_or(&true));
}

struct Run<'a> {
    study: &'a Study,
    settings: &'a Settings,
    rules: Rules,
    grids: Vec<WallGrid>,
    poses: Vec<Pose>,
    parts: Parts,
    near: Neighbours,
    sides: Vec<Sides>,
    rates: Vec<Rate>,
    coming: Vec<Coming>,
    next_id: u32,
    since: usize,
    /// kg.
    left: Vec<f64>,
    ledger: Ledger<'a>,
    out: Outcome,
}

/// Follows `study`; `watch` is told where it stands and stops it with `false`.
pub fn run(
    study: &Study,
    settings: &Settings,
    watch: &mut dyn FnMut(&Now) -> bool,
) -> Result<Outcome, ParticleError> {
    study.check(settings)?;
    let steps = (study.end / study.safe_step(settings)).ceil();
    if steps.is_nan() || steps > MOST_STEPS {
        return Err(ParticleError::TooMuch(format!(
            "it would take {steps:.1e} steps: follow a shorter time or take larger parcels"
        )));
    }
    let steps = steps as usize;
    let dt = study.end / steps as f64;
    let mut run = Run::new(study, settings, dt, steps);
    run.renew(0.0)?;
    run.settle();
    run.work(0.0, dt);
    run.sample(0.0);
    run.frame(0.0);
    let due = |i: usize, count: usize| {
        let before = |i: usize| i as u64 * count as u64 / steps as u64;
        before(i) != before(i - 1)
    };
    for i in 1..=steps {
        let time = dt * i as f64;
        run.go(time, dt)?;
        if i % TOLD == 0 {
            let now = Now {
                time,
                part: i as f64 / steps as f64,
                parcels: run.parts.at.len(),
            };
            if !watch(&now) {
                return Err(ParticleError::Stopped);
            }
        }
        if due(i, settings.samples.clamp(1, steps)) {
            run.sample(time);
        }
        if due(i, settings.frames.clamp(1, steps)) {
            run.frame(time);
        }
    }
    let [mean, hardest] = run.ledger.close();
    Ok(Outcome {
        mean,
        hardest,
        ..run.out
    })
}

impl<'a> Run<'a> {
    fn new(study: &'a Study, settings: &'a Settings, dt: f64, steps: usize) -> Run<'a> {
        let kernel = Kernel::new(SMOOTH * study.spacing);
        let rules = Rules {
            kernel,
            density: study.liquid.density,
            sound: study.sound(settings),
            mass: study.parcel(),
            viscosity: study.liquid.viscosity,
            calming: settings.calming,
            sticks: settings.sticks,
            gravity: study.gravity,
            spacing: study.spacing,
        };
        let mut parts = Parts::default();
        for (at, id) in study.start.iter().zip(0..) {
            parts.add(id, *at, DVec3::ZERO, rules.density, f64::NEG_INFINITY);
        }
        let outlets = study.walls.iter().flat_map(|w| &w.outlets).max();
        let grid = |w| WallGrid::new(w, kernel.reach());
        Run {
            rules,
            grids: study.walls.iter().map(grid).collect(),
            poses: Vec::new(),
            next_id: parts.at.len() as u32,
            parts,
            near: Neighbours::default(),
            sides: Vec::new(),
            rates: Vec::new(),
            coming: (0..study.inflows.len())
                .map(|i| Coming::new(study, i))
                .collect(),
            since: 0,
            left: vec![0.0; usize::from(outlets.copied().unwrap_or(0)) + 1],
            ledger: Ledger::new(&study.walls, settings.measured_from),
            out: Outcome {
                step: dt,
                steps,
                parcel: rules.mass,
                sound: rules.sound,
                ..Outcome::default()
            },
            study,
            settings,
        }
    }

    /// One step: half of the change of the speed, all of the way, and the
    /// other half with what acts at its end. For that density and speed are
    /// first told ahead by what changed them before.
    fn go(&mut self, time: f64, dt: f64) -> Result<(), ParticleError> {
        self.advance(time, dt)?;
        let mut ahead: Vec<(DVec3, f64)> =
            self.rates.iter().map(|r| (r.speed, r.density)).collect();
        self.since += 1;
        let enters = self.coming.iter().any(|c| time >= c.again(self.study));
        let mut gone = None;
        if enters || self.since >= LONGEST || self.near.is_old(&self.parts.at) {
            gone = self.renew(time)?;
        }
        self.work(time, dt);
        if let Some(keep) = gone {
            only(&mut ahead, &keep);
        }
        // Those that came in just now have changed by nothing.
        let p = &mut self.parts;
        for (i, (speed, density)) in ahead.into_iter().enumerate() {
            let r = &self.rates[i];
            p.velocity[i] += (r.speed - speed) * (0.5 * dt);
            p.density[i] += (r.density - density) * (0.5 * dt);
        }
        // Beside a wall nothing goes on towards it.
        for (v, sides) in p.velocity.iter_mut().zip(&self.sides) {
            for s in sides.iter().flatten() {
                if s.distance < NEAREST * self.study.spacing {
                    let wall = &self.study.walls[usize::from(s.wall)];
                    let towards = (*v - wall.velocity(s.foot, time)).dot(s.normal);
                    *v -= s.normal * towards.min(0.0);
                }
            }
        }
        Ok(())
    }

    /// Moves all parcels by what acted on them, but through no wall.
    fn advance(&mut self, time: f64, dt: f64) -> Result<(), ParticleError> {
        let after: Vec<Pose> = self.study.walls.iter().map(|w| w.pose(time)).collect();
        let way = Way {
            walls: &self.study.walls,
            grids: &self.grids,
            before: &self.poses,
            after: &after,
            time,
            spacing: self.study.spacing,
        };
        let (p, rates, sides) = (&self.parts, &self.rates, &self.sides);
        let mut moved = vec![(DVec3::ZERO, DVec3::ZERO); rates.len()];
        let threads = parallel::threads(self.settings.threads, self.near.near.len());
        parallel::each(threads, &mut moved, |i, own| {
            let r = &rates[i];
            let to = p.at[i] + (p.velocity[i] + r.speed * (0.5 * dt)) * dt;
            let velocity = p.velocity[i] + r.speed * dt;
            *own = match sides[i][0] {
                Some(_) => way.held(p.at[i], to, velocity),
                None => (to, velocity),
            };
        });
        let p = &mut self.parts;
        for (i, (at, velocity)) in moved.into_iter().enumerate() {
            // The walls are looked for less far away than that.
            let density = p.density[i] + self.rates[i].density * dt;
            let stays = at.distance(p.at[i]) <= self.study.spacing && velocity.is_finite();
            if !(stays && density > 0.0 && density.is_finite()) {
                return Err(ParticleError::Burst(time));
            }
            p.at[i] = at;
            p.velocity[i] = velocity;
            p.density[i] = density;
        }
        Ok(())
    }

    /// Takes away what left, lets in what comes, and looks for the neighbours
    /// of all. Says which were kept, when some were not.
    fn renew(&mut self, time: f64) -> Result<Option<Vec<bool>>, ParticleError> {
        self.since = 0;
        if self.parts.at.iter().any(|p| !p.is_finite()) {
            return Err(ParticleError::Burst(time));
        }
        let mut keep = vec![true; self.parts.at.len()];
        for (i, p) in self.parts.at.iter().enumerate() {
            let sides = self.sides.get(i).into_iter().flatten().flatten();
            let near = sides.filter(|s| s.distance < self.study.spacing);
            let outlet = near.filter_map(|s| {
                let wall = &self.study.walls[usize::from(s.wall)];
                wall.outlets.get(s.triangle as usize).copied()
            });
            let outlet = outlet.max().unwrap_or(0);
            if outlet > 0 || !self.study.room.has(*p) {
                self.left[usize::from(outlet)] += self.rules.mass;
                keep[i] = false;
            }
        }
        let some = keep.contains(&false);
        if some {
            self.parts.retain(&keep);
        }
        for c in &mut self.coming {
            for e in c.enter(self.study, time, self.rules.kernel.reach()) {
                let density = self.rules.density;
                (self.parts).add(self.next_id, e.at, e.velocity, density, e.free_at);
                self.next_id += 1;
            }
        }
        let count = self.parts.at.len();
        if count > self.settings.most {
            return Err(ParticleError::TooMuch(format!(
                "more than {} parcels at {time:.3} s: take larger ones or let less in",
                self.settings.most
            )));
        }
        let kernel = &self.rules.kernel;
        let threads = parallel::threads(self.settings.threads, 60 * count);
        let spare = SPARE * kernel.h;
        self.near = Neighbours::new(&self.parts.at, kernel.reach(), spare, threads);
        Ok(some.then_some(keep))
    }

    /// Gives the liquid of the start the pressure of what stands above it: in
    /// all that hangs together it goes by the highest place.
    fn settle(&mut self) {
        let up = self.study.up();
        let at = &self.parts.at;
        let mut level = vec![f64::NAN; at.len()];
        let beside = 1.8 * self.study.spacing;
        for first in 0..at.len() {
            if !level[first].is_nan() {
                continue;
            }
            level[first] = 0.0;
            let mut all = vec![first];
            let mut next = 0;
            while next < all.len() {
                let i = all[next];
                next += 1;
                for &j in self.near.of(i) {
                    let j = j as usize;
                    if level[j].is_nan() && at[i].distance(at[j]) < beside {
                        level[j] = 0.0;
                        all.push(j);
                    }
                }
            }
            let highs = all.iter().map(|i| at[*i].dot(up));
            let top = highs.fold(f64::NEG_INFINITY, f64::max) + 0.5 * self.study.spacing;
            all.iter().for_each(|i| level[*i] = top);
        }
        let pull = self.study.gravity.length() * self.rules.density;
        for i in 0..at.len() {
            let pressure = pull * (level[i] - at[i].dot(up));
            self.parts.density[i] = self.rules.density_at(pressure);
        }
    }

    /// Works out what acts on every parcel at `time`, and what the liquid does
    /// to the walls during `dt`.
    fn work(&mut self, time: f64, dt: f64) {
        self.poses = self.study.walls.iter().map(|w| w.pose(time)).collect();
        let around = Around {
            walls: &self.study.walls,
            grids: &self.grids,
            poses: &self.poses,
            time,
        };
        let parcels = Parcels {
            at: &self.parts.at,
            velocity: &self.parts.velocity,
            density: &self.parts.density,
        };
        work(
            &self.rules,
            parcels,
            &self.near,
            &around,
            &mut self.sides,
            &mut self.rates,
            self.settings.threads,
        );
        for (r, free_at) in self.rates.iter_mut().zip(&self.parts.free_at) {
            if time < *free_at {
                *r = Rate::default();
            }
            for hit in r.hits() {
                self.ledger.add(hit, &self.poses, dt);
            }
        }
        self.ledger.pass(dt);
    }

    fn sample(&mut self, time: f64) {
        let walls = self.ledger.sample(time);
        let (p, mass) = (&self.parts, self.rules.mass);
        let up = self.study.up();
        let count = p.at.len();
        let square: f64 = p.velocity.iter().map(|v| v.length_squared()).sum();
        let highs = p.at.iter().map(|p| p.dot(up));
        let fast = p.velocity.iter().map(|v| v.length());
        self.out.samples.push(Sample {
            time,
            parcels: count,
            mass: mass * count as f64,
            came: self.coming.iter().map(|c| mass * c.came() as f64).collect(),
            left: self.left.clone(),
            energy: 0.5 * mass * square,
            centre: p.at.iter().sum::<DVec3>() / count.max(1) as f64,
            highest: highs.fold(f64::NEG_INFINITY, f64::max),
            fastest: fast.fold(0.0, kangal_field::larger),
            walls,
        });
    }

    fn frame(&mut self, time: f64) {
        let p = &self.parts;
        let seen = |i: usize| Seen {
            id: p.id[i],
            at: p.at[i],
            velocity: p.velocity[i],
            pressure: self.rules.pressure(p.density[i]),
        };
        let off = |d: &f64| (d / self.rules.density - 1.0).abs();
        let squeezed = p.density.iter().map(off).fold(0.0, kangal_field::larger);
        let parcels = (0..p.at.len()).map(seen).collect();
        self.out.squeezed = kangal_field::larger(self.out.squeezed, squeezed);
        self.out.frames.push(Frame { time, parcels });
    }
}
