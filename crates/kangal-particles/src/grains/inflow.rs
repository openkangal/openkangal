// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grains that come in through an area, and those a vessel is filled with
//! before the start.

use super::state::Body;
use super::{Grain, Study};
use crate::error::ParticleError;
use crate::grid::Grid;
use crate::random::Chance;
use glam::DVec3;

#[derive(Clone, Debug)]
pub struct Inflow {
    pub name: String,
    pub kind: usize,
    /// The area they come through.
    pub area: Vec<[DVec3; 3]>,
    /// m/s.
    pub velocity: DVec3,
    /// kg/s.
    pub rate: f64,
    /// s; it may never end.
    pub from: f64,
    pub to: f64,
    pub mark: u32,
}

/// So often a free place is looked for before the grain waits.
const TRIES: usize = 40;

impl Inflow {
    pub(super) fn check(&self, kinds: usize) -> Result<(), ParticleError> {
        let name = &self.name;
        let good = self.kind < kinds
            && self.rate.is_finite()
            && self.rate >= 0.0
            && self.velocity.is_finite()
            && self.velocity.length() > 0.0
            && self.from.is_finite()
            && !self.to.is_nan();
        if !good {
            return ParticleError::input(format!("{name}: its rate or speed cannot be used"));
        }
        if self.size() <= 0.0 {
            return ParticleError::input(format!("{name} has no area"));
        }
        Ok(())
    }

    fn size(&self) -> f64 {
        self.area.iter().map(|t| area(*t)).sum()
    }

    /// kg that should have come in up to `time`.
    pub(super) fn wanted(&self, time: f64) -> f64 {
        self.rate * (time.min(self.to) - self.from).max(0.0)
    }

    /// A place on the area, all alike likely.
    fn place(&self, chance: &mut Chance) -> DVec3 {
        let mut left = chance.part() * self.size();
        let mut own = self.area[self.area.len() - 1];
        for t in &self.area {
            left -= area(*t);
            if left <= 0.0 {
                own = *t;
                break;
            }
        }
        let (u, v) = (chance.part().sqrt(), chance.part());
        own[0] * (1.0 - u) + own[1] * (u * (1.0 - v)) + own[2] * (u * v)
    }
}

fn area([a, b, c]: [DVec3; 3]) -> f64 {
    0.5 * (b - a).cross(c - a).length()
}

/// An inflow at work.
#[derive(Clone, Debug)]
pub(super) struct Coming {
    /// Its number in the study.
    of: usize,
    /// kg that came.
    pub came: f64,
    /// The size of the next one, which waits for its mass or its place.
    next: Option<f64>,
    /// When it is looked at again, s, and how often.
    pub again: f64,
    every: f64,
}

impl Coming {
    pub fn new(study: &Study, of: usize) -> Coming {
        let i = &study.inflows[of];
        let kind = &study.kinds[i.kind];
        // Until the last ones have cleared the area.
        let every = kind.shape.reach() * kind.sizes[1] / i.velocity.length();
        Coming {
            of,
            came: 0.0,
            next: None,
            again: i.from,
            every,
        }
    }

    /// Those that come in now, free of all `bodies` and, so says `clear` of a
    /// place and how far a grain reaches, of the walls.
    pub fn enter(
        &mut self,
        study: &Study,
        bodies: &[Body],
        clear: &dyn Fn(DVec3, f64) -> bool,
        time: f64,
        chance: &mut Chance,
    ) -> Vec<Grain> {
        let mut out: Vec<Grain> = Vec::new();
        if time < self.again {
            return out;
        }
        self.again = time + self.every;
        let inflow = &study.inflows[self.of];
        let kind = &study.kinds[inflow.kind];
        let wanted = inflow.wanted(time);
        let widest = study.kinds.iter().map(|k| k.shape.reach() * k.sizes[1]);
        let widest = widest
            .chain(bodies.iter().map(|b| b.reach))
            .fold(0.0, kangal_field::larger);
        let mut grid: Option<Grid> = None;
        let way = inflow.velocity.normalize();
        loop {
            let size =
                (self.next.take()).unwrap_or_else(|| chance.between(kind.sizes[0], kind.sizes[1]));
            let mass = study.mass(inflow.kind, size);
            if self.came + mass > wanted {
                self.next = Some(size);
                return out;
            }
            let there = grid.get_or_insert_with(|| {
                let at: Vec<DVec3> = bodies.iter().map(|b| b.at).collect();
                Grid::new(&at, 2.0 * widest)
            });
            let reach = kind.shape.reach() * size;
            let free = |p: DVec3| {
                let mut is_free = out.iter().all(|g| {
                    let apart = study.kinds[g.kind].shape.reach() * g.size + reach;
                    g.at.distance_squared(p) >= apart * apart
                });
                there.near(p, reach + widest, |i| {
                    let b = &bodies[i as usize];
                    is_free &= b.at.distance(p) >= b.reach + reach;
                });
                is_free && clear(p, reach)
            };
            let place = (0..TRIES)
                .map(|_| inflow.place(chance) + way * reach)
                .find(|p| free(*p));
            let Some(at) = place else {
                self.next = Some(size);
                return out;
            };
            self.came += mass;
            out.push(Grain {
                size,
                turn: chance.turn(),
                velocity: inflow.velocity,
                mark: inflow.mark,
                temperature: (study.more.warm.as_ref()).map_or(20.0, |w| w.inflows[self.of]),
                ..Grain::at(inflow.kind, at)
            });
        }
    }
}

/// Grains of `kind` at `places` ([`crate::hollow()`]), one after the other
/// until there are `mass` kg of them or no places are left; the sizes and how
/// they lie look like chance.
pub fn filled(
    study: &Study,
    kind: usize,
    places: &[DVec3],
    mass: Option<f64>,
    mark: u32,
    seed: u64,
) -> Vec<Grain> {
    let mut chance = Chance::new(seed);
    let [lo, hi] = study.kinds[kind].sizes;
    let mut sum = 0.0;
    let mut out = Vec::new();
    for at in places {
        let size = chance.between(lo, hi);
        sum += study.mass(kind, size);
        if mass.is_some_and(|m| sum > m) {
            break;
        }
        out.push(Grain {
            size,
            turn: chance.turn(),
            // So that no column stands still on a column.
            velocity: 0.02 * chance.shift(),
            mark,
            ..Grain::at(kind, *at)
        });
    }
    out
}
