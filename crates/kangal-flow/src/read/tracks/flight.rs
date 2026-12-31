// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way of one grain that feels eddies and may bounce
//! (docs/design/flow-case.md, "Grains that feel eddies").

use super::eddies::{Chance, Eddies};
use super::ride::{Alone, Hit, Leg, Rider};
use super::strike::Strike;
use super::{Particle, Track, TrackEnd, Tracks};
use crate::{Fluid, Place};
use glam::DVec3;

/// Of a cell in one step.
const FAR: f64 = 0.3;
/// Of the time an eddy is felt in one step.
const LONG: f64 = 0.5;
/// Eddies much shorter than the way through a cell do not make steps shorter
/// than this part of it: they shake a grain, and hardly move it.
const SHORT: f64 = 0.02;
/// A grain that comes back from a wall slower than this part of what it gains
/// by falling through a cell has come to rest on it.
const RESTS: f64 = 1e-3;

/// What all grains of a swarm have in common.
#[derive(Clone, Copy)]
pub struct Flight<'a> {
    pub fluid: Fluid,
    /// None: they feel the mean flow alone.
    pub eddies: Option<&'a Eddies>,
    /// What each wall, and each side of the box of a stream, does with them. From a side where
    /// a stream comes or goes [`Strike::Sticks`]: they are gone.
    pub strike: &'a (dyn Fn(Place) -> Strike + Sync),
    pub seed: u64,
}

/// Operations of the way of one grain, roughly; and grains a thread takes at once.
const WAY: usize = 500_000;
const AT_ONCE: usize = 8;

impl Tracks<'_> {
    /// The ways of `count` grains, each from the place and with the size `of` tells. The same
    /// for any number of threads.
    pub fn flights(
        &self,
        count: usize,
        flight: &Flight,
        of: impl Fn(usize) -> (DVec3, Particle) + Sync,
    ) -> Vec<Track> {
        let mut out: Vec<Option<Track>> = vec![None; count];
        crate::parallel::pieces(&mut out, AT_ONCE, WAY, |first, piece| {
            for (k, track) in piece.iter_mut().enumerate() {
                let (start, particle) = of(first + k);
                *track = Some(self.flight(start, None, &particle, flight, (first + k) as u64));
            }
        });
        out.into_iter().flatten().collect()
    }

    /// The way of grain `number` from `start`, where it moves at `velocity`
    /// m/s; none: with the fluid.
    pub fn flight(
        &self,
        start: DVec3,
        velocity: Option<DVec3>,
        particle: &Particle,
        flight: &Flight,
        number: u64,
    ) -> Track {
        self.ride((start, velocity), *particle, flight, number, &mut Alone)
    }

    /// The same with something that goes along: it is told of every step and may change
    /// the grain.
    pub(crate) fn ride(
        &self,
        (start, velocity): (DVec3, Option<DVec3>),
        mut particle: Particle,
        flight: &Flight,
        number: u64,
        rider: &mut dyn Rider,
    ) -> Track {
        let mut chance = Chance::of(flight.seed, number);
        let (mut p, mut time) = (start, 0.0);
        let mut v = velocity.unwrap_or_else(|| self.velocity(start));
        let mut out = Track {
            points: vec![p],
            speed: vec![v.length()],
            time: vec![0.0],
            bounces: 0,
            end: TrackEnd::Lingers,
        };
        if !self.is_inside(start) {
            out.end = TrackEnd::Outside;
            return out;
        }
        let mut swing = chance.normal();
        // The wall it slides along, by its outward normal.
        let mut on: Option<DVec3> = None;
        let steps = match flight.eddies {
            Some(_) => 6 * self.steps,
            None => self.steps,
        };
        for _ in 0..steps {
            let slow = settling_time(&particle, &flight.fluid);
            let weight = particle.gravity * (1.0 - flight.fluid.density / particle.density);
            let Some(cell) = self.near.nearest(p).map(|c| c as usize) else {
                break;
            };
            let mean = self.velocity(p);
            let way = if v == DVec3::ZERO { mean } else { v };
            let size = (self.mesh.flat).along(cell, self.mesh.volume[cell], way);
            let here = flight.eddies.map(|e| e.at(&self.near, p));
            let shakes = here.map_or(0.0, |h| h.size);
            let fastest = v.length().max(mean.length() + shakes);
            let falls = (2.0 * size * weight.length()).sqrt();
            if fastest.max(falls) <= f64::MIN_POSITIVE {
                break;
            }
            let mut step = FAR * size / fastest.max(falls);
            let mut around = mean;
            if let Some(here) = here {
                let slip = mean - v;
                let [_, shortest] = here.felt(slip.length());
                step = step.min((LONG * shortest).max(SHORT * step));
                let settles = slow / slower(&particle, &flight.fluid, slip.length());
                swing = here.next(swing, step, slip, settles, &mut chance);
                around += swing * here.size;
            }
            let settle = slow / slower(&particle, &flight.fluid, (around - v).length());
            let end = around + weight * settle;
            let free = end + (v - end) * (-step / settle).exp();
            let mut next = free;
            if let Some(n) = on {
                match next.dot(n) {
                    into if into >= 0.0 => next -= n * into,
                    _ => on = None,
                }
                if next.length() < RESTS * falls.max(mean.length()) {
                    out.end = self.lies_on(p, n);
                    break;
                }
            }
            // Midway between both: exact for a steady pull.
            let to = p + (v + next) * (0.5 * step);
            let met = self.hits(p, to);
            let part = met.map_or(1.0, |m| m.2);
            let leg = Leg {
                cell,
                at: p,
                around,
                before: v,
                after: v.lerp(free, part),
                goes: v.lerp(next, part),
                time: part * step,
                weight,
            };
            time += part * step;
            let Some((grain, goes)) = rider.flown(&leg, particle) else {
                push(&mut out, p.lerp(to, part), leg.goes, time);
                out.end = TrackEnd::Gone;
                break;
            };
            particle = grain;
            let Some((bound, n, _)) = met else {
                (p, v) = (to, goes);
                push(&mut out, p, v, time);
                continue;
            };
            let place = self.mesh.bounds[bound].place;
            // A hair inside, so that the same wall is not hit again.
            p = p.lerp(to, part) - n * (1e-6 * size);
            let hit = goes;
            let back = match place {
                Place::Opening(_) => None,
                _ => {
                    let own = Hit {
                        bound,
                        out: n,
                        velocity: hit,
                    };
                    rider.struck(&own, &particle, (flight.strike)(place))
                }
            };
            push(&mut out, p, back.unwrap_or(hit), time);
            let Some(back) = back else {
                out.end = TrackEnd::At(place);
                break;
            };
            out.bounces += usize::from(matches!(place, Place::Wall(_)));
            v = back;
            let pressed = (next - leg.goes).dot(n) / (1.0 - part).max(1e-3);
            // So slow that it would be back within the step: it slides on.
            if -v.dot(n) < 0.5 * pressed.max(RESTS * falls) {
                v -= n * v.dot(n);
                on = Some(n);
            }
        }
        out
    }

    /// The wall under a grain that has come to rest.
    fn lies_on(&self, p: DVec3, n: DVec3) -> TrackEnd {
        let cell = self.near.nearest(p).map(|c| c as usize);
        let found = cell.and_then(|cell| {
            (self.pieces_of(cell))
                .filter(|b| !matches!(b.place, Place::Opening(_)))
                .find(|b| b.area.normalize_or_zero().dot(n) > 0.9)
        });
        found.map_or(TrackEnd::Lingers, |b| TrackEnd::At(b.place))
    }

    /// The boundary met on the way from `p` to `to`: the number of its piece, its outward
    /// normal, and the part of the way.
    fn hits(&self, p: DVec3, to: DVec3) -> Option<(usize, DVec3, f64)> {
        let cell = self.near.nearest(to)? as usize;
        let beyond = self.numbers_of(cell).filter_map(|i| {
            let b = &self.mesh.bounds[i];
            let n = b.area.try_normalize()?;
            let on = self.mesh.bound_centre(b);
            let (before, after) = ((p - on).dot(n), (to - on).dot(n));
            let part = (before / (before - after)).clamp(0.0, 1.0);
            let is_struck = after > 0.0 && self.is_struck(cell, b, p.lerp(to, part));
            is_struck.then_some((i, n, part))
        });
        beyond.min_by(|a, b| a.2.total_cmp(&b.2))
    }
}

fn push(out: &mut Track, p: DVec3, v: DVec3, time: f64) {
    out.points.push(p);
    out.speed.push(v.length());
    out.time.push(time);
}

/// s, in the slowest flow (Stokes).
pub(crate) fn settling_time(particle: &Particle, fluid: &Fluid) -> f64 {
    particle.density * particle.diameter.powi(2) / (18.0 * fluid.viscosity)
}

/// So many times the drag of the slowest flow (Schiller and Naumann 1933).
pub(crate) fn slower(particle: &Particle, fluid: &Fluid, slip: f64) -> f64 {
    let re = fluid.density * slip * particle.diameter / fluid.viscosity;
    1.0 + 0.15 * re.powf(0.687)
}
