// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is followed: grains, walls, what comes in, and for how long.

use super::bonds::Tie;
use super::damp::TAKES;
use super::law::Law;
use super::state::Body;
use super::{Bond, Damp, Inflow, Rub, Shape, Stone, Stuff, Warm};
use crate::error::ParticleError;
use crate::room::Room;
use crate::walls::Wall;
use glam::{DQuat, DVec3};

/// Grains of one shape and material.
#[derive(Clone, Debug)]
pub struct Kind {
    pub shape: Shape,
    /// The number of its material.
    pub stuff: usize,
    /// The smallest and the largest, as parts of the shape's size; all sizes
    /// between are alike frequent by number.
    pub sizes: [f64; 2],
}

/// A grain at the start.
#[derive(Clone, Copy, Debug)]
pub struct Grain {
    pub kind: usize,
    pub size: f64,
    pub at: DVec3,
    pub turn: DQuat,
    /// m/s and rad/s.
    pub velocity: DVec3,
    pub spin: DVec3,
    /// Grains of one mark are alike when mixing is judged.
    pub mark: u32,
    /// °C; of no matter where heat is not followed.
    pub temperature: f64,
}

impl Grain {
    /// At rest.
    pub fn at(kind: usize, at: DVec3) -> Grain {
        Grain {
            kind,
            size: 1.0,
            at,
            turn: DQuat::IDENTITY,
            velocity: DVec3::ZERO,
            spin: DVec3::ZERO,
            mark: 0,
            temperature: 20.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Study {
    pub stuffs: Vec<Stuff>,
    /// What happens between material `a` and `b`: `rubs[a][b]`, the same as
    /// `rubs[b][a]`.
    pub rubs: Vec<Vec<Rub>>,
    pub kinds: Vec<Kind>,
    pub walls: Vec<Wall>,
    pub start: Vec<Grain>,
    pub inflows: Vec<Inflow>,
    /// m/s².
    pub gravity: DVec3,
    /// What leaves it is gone.
    pub room: Room,
    /// s.
    pub end: f64,
    pub more: More,
}

/// What grains do beside pushing and rubbing; nothing of it unless asked.
#[derive(Clone, Debug, Default)]
pub struct More {
    pub damp: Option<Damp>,
    pub warm: Option<Warm>,
    pub breaks: Option<Breaks>,
    /// Between grains of the start.
    pub bonds: Vec<Bond>,
}

/// Which grains break is asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breaks {
    pub stone: Stone,
    /// A grain stands for so many times smaller ones: these are what breaks.
    pub coarser: f64,
}

#[derive(Clone, Debug)]
pub struct Settings {
    /// The step, s; `None`: as long as is safe.
    pub step: Option<f64>,
    /// So many moments are kept for pictures, evenly spread.
    pub frames: usize,
    /// So many points a curve over the time has.
    pub samples: usize,
    /// The pushes on the walls are averaged from this time on, s.
    pub measured_from: f64,
    /// More grains than this are refused.
    pub most: usize,
    pub threads: Option<usize>,
    /// Decides what looks like chance.
    pub seed: u64,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            step: None,
            frames: 60,
            samples: 200,
            measured_from: 0.0,
            most: 1_000_000,
            threads: None,
            seed: 1,
        }
    }
}

/// Where a run stands.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    /// s.
    pub time: f64,
    pub part: f64,
    pub grains: usize,
}

/// A step is this part of what a wave needs over the smallest ball, and of
/// how long the fastest blow lasts.
const OF_CROSSING: f64 = 0.2;
const OF_BLOW: f64 = 1.0 / 25.0;

impl Study {
    pub(crate) fn mass(&self, kind: usize, size: f64) -> f64 {
        let kind = &self.kinds[kind];
        self.stuffs[kind.stuff].density * kind.shape.volume() * size.powi(3)
    }

    /// By two materials: `a` times the number of materials and `b`.
    pub(super) fn laws(&self) -> Vec<Law> {
        let of = |a: usize| {
            let b = 0..self.stuffs.len();
            b.map(move |b| Law::new(&self.stuffs[a], &self.stuffs[b], self.rubs[a][b]))
        };
        (0..self.stuffs.len()).flat_map(of).collect()
    }

    /// The fastest anything will meet: walls, what comes in, and a fall
    /// through the room.
    fn fastest(&self) -> f64 {
        let walls = self.walls.iter().map(Wall::fastest);
        let inflows = self.inflows.iter().map(|i| i.velocity.length());
        let start = self.start.iter().map(|g| g.velocity.length());
        let first = walls
            .chain(inflows)
            .chain(start)
            .fold(0.0, kangal_field::larger);
        let fall = self.gravity.abs().dot(self.room.size());
        (first * first + 2.0 * fall).sqrt()
    }

    /// The longest step that is safe, s.
    pub fn safe_step(&self) -> f64 {
        let laws = self.laws();
        let fast = self.fastest().max(1e-3);
        let mut step = f64::INFINITY;
        for k in &self.kinds {
            let radius = k.shape.finest() * k.sizes[0];
            let stuff = &self.stuffs[k.stuff];
            step = step.min(OF_CROSSING * stuff.crossing(radius));
            let mass = 4.0 / 3.0 * std::f64::consts::PI * radius.powi(3) * stuff.density;
            for law in &laws[k.stuff * self.stuffs.len()..(k.stuff + 1) * self.stuffs.len()] {
                step = step.min(OF_BLOW * law.lasts(0.5 * radius, 0.5 * mass, fast));
            }
            if let Some(damp) = &self.more.damp {
                // Slowed by water it must not turn round within a step.
                step = step.min(OF_CROSSING * mass / damp.slows_most(radius).max(1e-300));
            }
        }
        let ties = self.ties();
        for t in &ties {
            let [a, b] = t
                .grains
                .map(|g| Body::new(self, &self.start[g as usize], g));
            let inertia = |g: &Body| 0.4 * g.mass * g.reach * g.reach;
            step = step.min(t.step(a.mass.min(b.mass), inertia(&a).min(inertia(&b))));
        }
        step
    }

    pub(super) fn ties(&self) -> Vec<Tie> {
        let at = |g: u32| &self.start[g as usize];
        let all = self.more.bonds.iter();
        all.map(|b| Tie::new(*b, b.grains.map(at))).collect()
    }

    /// So far apart two bodies still do something to each other, m.
    pub(super) fn longest(&self) -> f64 {
        let laws = self.laws();
        let mut out = 0.0f64;
        for k in &self.kinds {
            let radii = k.shape.balls().iter().map(|b| b.radius);
            let radius = radii.fold(0.0, kangal_field::larger) * k.sizes[1];
            // A ball on a wall is the flattest contact there is.
            for law in &laws[k.stuff * self.stuffs.len()..(k.stuff + 1) * self.stuffs.len()] {
                out = out.max(law.reach(radius));
            }
            if let Some(damp) = &self.more.damp {
                let mass = self.stuffs[k.stuff].density * k.shape.volume() * k.sizes[1].powi(3);
                let most = 2.0 * TAKES * damp.water(mass);
                out = out.max(
                    damp.breaks(most, radius)
                        .max(damp.breaks(most, 2.0 * radius)),
                );
            }
            if let Some(warm) = &self.more.warm {
                out = out.max(warm.reach(2.0 * radius));
            }
        }
        out
    }

    fn check_more(&self) -> Result<(), ParticleError> {
        let more = &self.more;
        let flat = self.kinds.iter().any(|k| k.shape.flat().is_some());
        if flat && !self.kinds.iter().all(|k| k.shape.flat().is_some()) {
            return ParticleError::input("grains with flat faces do not go with round ones");
        }
        let sticks = self.rubs.iter().flatten().any(|r| r.sticky > 0.0);
        if flat && (sticks || more.damp.is_some() || more.warm.is_some()) {
            return ParticleError::input(
                "grains with flat faces are dry and loose, and lead no heat: how wide they touch \
                 is not known well enough",
            );
        }
        if let Some(damp) = &more.damp {
            damp.check()?;
            if self.rubs.iter().flatten().any(|r| r.soft && r.sticky > 0.0) {
                return ParticleError::input("grains are damp or soft and sticky, not both");
            }
            for (i, k) in self.kinds.iter().enumerate() {
                damp.fits(self.mass(i, k.sizes[1]), k.shape.finest() * k.sizes[1])?;
            }
        }
        if let Some(warm) = &more.warm {
            warm.check(self.stuffs.len(), self.inflows.len(), self.walls.len())?;
        }
        if let Some(b) = &more.breaks {
            b.stone.check()?;
            if !(b.coarser >= 1.0 && b.coarser.is_finite()) {
                return ParticleError::input("a grain stands for one or more");
            }
        }
        more.bonds.iter().try_for_each(|b| b.check(&self.start))
    }

    pub(crate) fn check(&self) -> Result<(), ParticleError> {
        let n = self.stuffs.len();
        if self.rubs.len() != n || self.rubs.iter().any(|r| r.len() != n) {
            return ParticleError::input("friction is not given for every pair of materials");
        }
        self.stuffs.iter().try_for_each(Stuff::check)?;
        for a in 0..n {
            for b in 0..n {
                self.rubs[a][b].check()?;
                if self.rubs[a][b] != self.rubs[b][a] {
                    return ParticleError::input("friction of a pair is given twice, unlike");
                }
            }
        }
        for w in &self.walls {
            w.check()?;
            if w.stuff >= n {
                return ParticleError::input(format!("{} has no material", w.name));
            }
        }
        let good = |k: &Kind| {
            let [lo, hi] = k.sizes;
            k.stuff < n && lo > 0.0 && lo <= hi && hi.is_finite()
        };
        if self.kinds.is_empty() || !self.kinds.iter().all(good) {
            return ParticleError::input("the sizes of the grains cannot be used");
        }
        let known = |g: &Grain| {
            let moves = g.at.is_finite() && g.velocity.is_finite() && g.spin.is_finite();
            g.kind < self.kinds.len() && g.size > 0.0 && g.size.is_finite() && moves
        };
        if !self.start.iter().all(known) {
            return ParticleError::input("a grain of the start cannot be used");
        }
        for i in &self.inflows {
            i.check(self.kinds.len())?;
        }
        if self.start.is_empty() && self.inflows.is_empty() {
            return ParticleError::input("there are no grains: none at the start, none come in");
        }
        if !self.gravity.is_finite() || !self.room.is_usable() {
            return ParticleError::input("the weight or the room cannot be used");
        }
        if !(self.end.is_finite() && self.end > 0.0) {
            return ParticleError::input("the time to follow has to be above 0");
        }
        self.check_more()
    }
}
