// SPDX-License-Identifier: AGPL-3.0-or-later
//! Follows the grains, step after step.

mod beside;

use super::blows::{Blow, Blows, Work};
use super::bonds::Tie;
use super::contacts::{Around, Contacts, Rules};
use super::inflow::Coming;
use super::state::{follow, parts, Body, Part};
use super::warm::CALM;
use super::{paths, waters, Frame, Grain, Now, Outcome, Sample, Seen, Settings, Study};
use crate::error::ParticleError;
use crate::parallel;
use crate::random::Chance;
use crate::walls::{Ledger, Motion, Pose, Swung, WallGrid, BALL};
use beside::born;
use glam::DVec3;

/// The neighbours are those up to this part of the largest radius away, and
/// kept for so many steps at most.
const SPARE: f64 = 0.35;
const LONGEST: usize = 500;
/// The user is asked for a stop, and told where it stands, so often.
const TOLD: usize = 25;
/// The heat is summed up over so many steps at most.
const WARMED: usize = 100;
/// More steps than this are refused.
const MOST_STEPS: f64 = 2e9;

struct Run<'a> {
    study: &'a Study,
    settings: &'a Settings,
    rules: Rules<'a>,
    grids: Vec<WallGrid>,
    poses: Vec<Pose>,
    bodies: Vec<Body>,
    parts: Vec<Part>,
    /// Where the balls of each body start.
    first: Vec<u32>,
    contacts: Contacts,
    coming: Vec<Coming>,
    chance: Chance,
    next_id: u32,
    since: usize,
    left: Vec<f64>,
    ledger: Ledger<'a>,
    /// By wall; those that do not swing stay as they are.
    swings: Vec<Swung>,
    ties: Vec<Tie>,
    /// Bodies held by a bond, by their own number, rising.
    held: Vec<[u32; 2]>,
    has_snapped: bool,
    ended: Vec<Blow>,
    blows: Vec<Blows>,
    work: Work,
    /// Steps since the grains were brought up to their heat, and how many it
    /// may take.
    warmed: [usize; 2],
    out: Outcome,
}

/// Follows `study`; `watch` is told where it stands and stops it with `false`.
pub fn run(
    study: &Study,
    settings: &Settings,
    watch: &mut dyn FnMut(&Now) -> bool,
) -> Result<Outcome, ParticleError> {
    study.check()?;
    let wanted = settings.step.unwrap_or_else(|| study.safe_step());
    if !(wanted > 0.0 && wanted.is_finite()) {
        return ParticleError::input("the step of the time has to be above zero");
    }
    let steps = (study.end / wanted).ceil();
    if !(1.0..=MOST_STEPS).contains(&steps) {
        return Err(ParticleError::TooMuch(format!(
            "it would take {steps:.1e} steps: follow a shorter time, softer or larger grains"
        )));
    }
    let steps = steps as usize;
    let dt = study.end / steps as f64;
    let mut run = Run::new(study, settings, dt, steps);
    run.renew(0.0)?;
    run.push(0.0, dt);
    run.begin();
    run.sample(0.0);
    run.frame(0.0);
    let due = |i: usize, count: usize| {
        let before = |i: usize| i as u64 * count as u64 / steps as u64;
        before(i) != before(i - 1)
    };
    for i in 1..=steps {
        let time = dt * i as f64;
        run.set_off(dt);
        follow(&run.bodies, &mut run.parts);
        run.since += 1;
        let enters = run.coming.iter().any(|c| time >= c.again);
        if enters || run.has_snapped || run.since >= LONGEST || run.contacts.is_old(&run.parts) {
            run.renew(time)?;
        }
        run.push(time, dt);
        run.arrive(dt);
        if i % TOLD == 0 {
            let now = Now {
                time,
                part: i as f64 / steps as f64,
                grains: run.bodies.len(),
            };
            if !watch(&now) {
                return Err(ParticleError::Stopped);
            }
        }
        if due(i, settings.samples.clamp(1, steps)) {
            run.sample(time);
            if !run.out.samples.last().is_none_or(|s| s.energy.is_finite()) {
                return Err(ParticleError::Burst(time));
            }
        }
        if due(i, settings.frames.clamp(1, steps)) {
            run.frame(time);
        }
    }
    let Some(warm) = study.more.warm.as_ref().filter(|w| w.until > study.end) else {
        return Ok(run.finish());
    };
    let grains = run.bodies.len();
    run.goes_on(warm.until, &mut |part| {
        watch(&Now {
            time: study.end + part * (warm.until - study.end),
            part: 1.0,
            grains,
        })
    })?;
    Ok(run.finish())
}

impl<'a> Run<'a> {
    fn new(study: &'a Study, settings: &'a Settings, dt: f64, steps: usize) -> Run<'a> {
        let widest = |k: &super::Kind| {
            let radii = k.shape.balls().iter().map(|b| b.radius);
            radii.fold(0.0, kangal_field::larger) * k.sizes[1]
        };
        let own = study
            .kinds
            .iter()
            .map(widest)
            .fold(0.0, kangal_field::larger);
        let given = study
            .start
            .iter()
            .map(|g| g.size * widest(&study.kinds[g.kind]));
        let reach = given.fold(own, f64::max);
        let outlets = study.walls.iter().flat_map(|w| &w.outlets).max();
        let rules = Rules::of(study);
        let reach = reach + rules.longest;
        let bodies = study
            .start
            .iter()
            .zip(0..)
            .map(|(g, id)| born(study, settings, g, id));
        let bodies: Vec<Body> = bodies.collect();
        let whole = bodies.iter().map(|b| b.mass).sum();
        Run {
            rules,
            swings: vec![Swung::default(); study.walls.len()],
            ties: study.ties(),
            held: Vec::new(),
            has_snapped: false,
            ended: Vec::new(),
            blows: Vec::new(),
            work: Work::default(),
            warmed: [0, 1],
            grids: study
                .walls
                .iter()
                .map(|w| WallGrid::new(w, reach))
                .collect(),
            poses: Vec::new(),
            bodies,
            parts: Vec::new(),
            first: Vec::new(),
            contacts: Contacts::default(),
            coming: (0..study.inflows.len())
                .map(|i| Coming::new(study, i))
                .collect(),
            chance: Chance::new(settings.seed),
            next_id: study.start.len() as u32,
            since: 0,
            left: vec![0.0; usize::from(outlets.copied().unwrap_or(0)) + 1],
            ledger: Ledger::new(&study.walls, settings.measured_from),
            out: Outcome {
                step: dt,
                steps,
                whole,
                ..Outcome::default()
            },
            study,
            settings,
        }
    }

    /// Takes away what left, lets in what comes, and looks for the
    /// neighbours of all.
    fn renew(&mut self, time: f64) -> Result<(), ParticleError> {
        self.since = 0;
        self.has_snapped = false;
        let room = &self.study.room;
        if self.study.more.damp.is_some() {
            let leaves = |b: &Body| b.leaves.is_some() || !room.has(b.at);
            waters::let_go(&self.contacts, &self.parts, &mut self.bodies, &leaves);
        }
        // The number each ball had before, by the bodies that stay.
        let mut was = Vec::with_capacity(self.parts.len());
        let first = std::mem::take(&mut self.first);
        let mut kept = Vec::with_capacity(self.bodies.len());
        for (i, b) in std::mem::take(&mut self.bodies).into_iter().enumerate() {
            if !b.at.is_finite() {
                return Err(ParticleError::Burst(time));
            }
            let outlet = b.leaves.or((!room.has(b.at)).then_some(0));
            if let Some(outlet) = outlet {
                self.left[usize::from(outlet)] += b.mass;
                self.work.left += b.energy();
                continue;
            }
            match first.get(i..=i + 1) {
                Some(own) => was.extend(own[0]..own[1]),
                None => {
                    let balls = self.study.kinds[b.kind as usize].shape.balls().len();
                    was.extend(std::iter::repeat_n(u32::MAX, balls));
                }
            }
            kept.push(b);
        }
        self.bodies = kept;
        let (walls, grids, swings) = (&self.study.walls, &self.grids, &self.swings);
        let clear = |p: DVec3, reach: f64| {
            let mut found = Vec::new();
            walls
                .iter()
                .zip(grids)
                .zip(swings)
                .all(|((w, grid), swung)| {
                    // The area they come from is as far away as they reach.
                    let pose = match w.motion {
                        Motion::Swings(h) => h.pose(swung.angle),
                        _ => w.pose(time),
                    };
                    grid.touches(pose.back(p), 0.97 * reach, BALL, &mut found);
                    found.is_empty() || !w.is_there(time)
                })
        };
        for c in &mut self.coming {
            let new: Vec<Grain> = c.enter(self.study, &self.bodies, &clear, time, &mut self.chance);
            for g in &new {
                let new = born(self.study, self.settings, g, self.next_id);
                self.work.came += new.energy();
                self.out.whole += new.mass;
                self.bodies.push(new);
                self.next_id += 1;
            }
        }
        if self.bodies.len() > self.settings.most {
            return Err(ParticleError::TooMuch(format!(
                "more than {} grains at {time:.3} s: take larger grains or let fewer in",
                self.settings.most
            )));
        }
        (self.parts, self.first) = parts(self.study, &self.bodies);
        was.resize(self.parts.len(), u32::MAX);
        let widest = self
            .parts
            .iter()
            .map(|p| p.radius)
            .fold(0.0, kangal_field::larger);
        let threads = parallel::threads(self.settings.threads, 20 * self.parts.len());
        // Ties whose ends have both stayed; the others go with them.
        let is_there = |id: &u32| self.bodies.binary_search_by_key(id, |b| b.id).is_ok();
        self.ties.retain(|t| t.grains.iter().all(is_there));
        self.held = self.ties.iter().map(|t| t.grains).collect();
        self.held.sort_unstable();
        let (held, bodies) = (&self.held, &self.bodies);
        let is_held = |a: u32, b: u32| {
            let [a, b] = [a, b].map(|k| bodies[k as usize].id);
            !held.is_empty() && held.binary_search(&[a.min(b), a.max(b)]).is_ok()
        };
        let reaches = [SPARE * widest, self.rules.longest];
        (self.contacts).renew(&self.parts, &was, reaches, &is_held, threads);
        Ok(())
    }

    /// What is there at the start came in with its motion.
    fn begin(&mut self) {
        let motion: f64 = self.bodies.iter().map(Body::energy).sum();
        self.work = Work {
            came: motion + self.work.springs,
            springs: self.work.springs,
            ..Work::default()
        };
        self.blows.clear();
    }

    /// The first half of a step and all of the way.
    fn set_off(&mut self, dt: f64) {
        let gravity = self.study.gravity;
        for b in &mut self.bodies {
            let before = b.at;
            b.set_off(dt);
            self.work.weight += b.mass * gravity.dot(b.at - before);
        }
        for (w, now) in self.study.walls.iter().zip(&mut self.swings) {
            if let Motion::Swings(h) = w.motion {
                h.set_off(now, gravity, dt);
            }
        }
    }

    fn arrive(&mut self, dt: f64) {
        let gravity = self.study.gravity;
        for b in &mut self.bodies {
            b.arrive(dt);
        }
        for (w, now) in self.study.walls.iter().zip(&mut self.swings) {
            if let Motion::Swings(h) = w.motion {
                h.arrive(now, gravity, dt);
            }
        }
    }

    /// Works out what acts on every grain at `time`, and what the grains do to
    /// the walls during `dt`.
    fn push(&mut self, time: f64, dt: f64) {
        let pose = |(w, now): (&crate::walls::Wall, &Swung)| match w.motion {
            Motion::Swings(h) => h.pose(now.angle),
            _ => w.pose(time),
        };
        self.poses = self
            .study
            .walls
            .iter()
            .zip(&self.swings)
            .map(pose)
            .collect();
        let swings: Vec<f64> = self.swings.iter().map(|s| s.speed).collect();
        let around = Around {
            walls: &self.study.walls,
            grids: &self.grids,
            poses: &self.poses,
            swings: &swings,
            time,
        };
        let threads = self.settings.threads;
        (self.contacts).work(&self.parts, &self.bodies, &around, &self.rules, dt, threads);
        let gravity = self.study.gravity;
        self.swings.iter_mut().for_each(|s| s.pushed = 0.0);
        let mut deepest = 0.0f64;
        let (mut springs, mut fastest) = (0.0, 0.0f64);
        let warm = self.study.more.warm.as_ref();
        let mut is_told = false;
        for (i, b) in self.bodies.iter_mut().enumerate() {
            b.force = gravity * b.mass;
            b.moment = DVec3::ZERO;
            b.press = 0.0;
            let own = self.first[i] as usize..self.first[i + 1] as usize;
            let mut leads = 0.0;
            for felt in &self.contacts.felt[own] {
                b.force += felt.force;
                b.moment += felt.moment;
                b.press += felt.press;
                deepest = deepest.max(felt.deepest);
                springs += felt.held;
                self.work.walls += felt.work;
                for (sum, own) in self.work.lost.iter_mut().zip(felt.lost) {
                    *sum += own;
                }
                b.heat += felt.warms[0] * dt + felt.warms[2];
                leads += felt.warms[1];
                is_told |= felt.is_told;
                if felt.outlet > 0 {
                    b.leaves = Some(felt.outlet);
                }
                for hit in felt.hits() {
                    self.ledger.add(hit, &self.poses, dt);
                    let w = usize::from(hit.wall);
                    if let Motion::Swings(h) = self.study.walls[w].motion {
                        let turns = (hit.at - h.point).cross(hit.force);
                        self.swings[w].pushed += turns.dot(h.axis);
                    }
                }
            }
            if let Some(warm) = warm {
                let gas = paths::to_gas(self.study, warm, b);
                if let Some(g) = warm.gas {
                    b.heat += gas * (g.temperature - b.temperature) * dt;
                }
                let holds = b.mass * warm.capacity[self.study.kinds[b.kind as usize].stuff];
                fastest = kangal_field::larger(fastest, (leads + gas) / holds);
            }
        }
        self.work.springs = springs;
        self.bend();
        if is_told {
            self.strike(time);
        }
        if let Some(warm) = warm {
            self.warmed[0] += 1;
            if self.warmed[0] >= self.warmed[1] {
                self.warm_up(warm);
                let most = (CALM / (fastest * dt).max(1e-300)) as usize;
                self.warmed = [0, most.clamp(1, WARMED)];
            }
        }
        self.ledger.pass(dt);
        self.out.deepest = self.out.deepest.max(deepest);
    }

    /// °C, by what each grain holds.
    fn mean_temperature(&self) -> Option<f64> {
        let warm = self.study.more.warm.as_ref()?;
        let kinds = &self.study.kinds;
        let of = |b: &Body| b.mass * warm.capacity[kinds[b.kind as usize].stuff];
        let whole: f64 = self.bodies.iter().map(of).sum();
        let sum: f64 = self.bodies.iter().map(|b| of(b) * b.temperature).sum();
        (whole > 0.0).then(|| sum / whole)
    }

    fn turned(&self) -> Vec<f64> {
        self.swings.iter().map(|s| s.angle).collect()
    }

    fn sample(&mut self, time: f64) {
        let walls = self.ledger.sample(time);
        let own = Sample {
            time,
            grains: self.bodies.len(),
            mass: self.bodies.iter().map(|b| b.mass).sum(),
            came: self.coming.iter().map(|c| c.came).collect(),
            left: self.left.clone(),
            energy: self.bodies.iter().map(Body::energy).sum(),
            walls,
            temperature: self.mean_temperature(),
            water: waters::whole(&self.contacts, &self.bodies),
            turned: self.turned(),
        };
        self.out.samples.push(own);
    }

    fn frame(&mut self, time: f64) {
        let seen = |b: &Body| Seen {
            id: b.id,
            kind: b.kind,
            mark: b.mark,
            size: b.size,
            at: b.at,
            turn: b.turn,
            velocity: b.velocity,
            press: b.press,
            temperature: b.temperature,
            is_broken: self.study.more.breaks.is_some() && b.strength.is_none(),
        };
        let frame = Frame {
            time,
            grains: self.bodies.iter().map(seen).collect(),
            turned: self.turned(),
        };
        self.out.frames.push(frame);
    }

    fn finish(mut self) -> Outcome {
        [self.out.mean, self.out.hardest] = self.ledger.close();
        let end = self.study.end;
        if self.study.more.bonds.is_empty() {
            let motion = self.bodies.iter().map(Body::energy).sum();
            self.out.work = Some(Work {
                motion,
                ..self.work
            });
        }
        self.out.blows = std::mem::take(&mut self.blows);
        self.out.wanted = self.study.inflows.iter().map(|i| i.wanted(end)).collect();
        self.out
    }
}
