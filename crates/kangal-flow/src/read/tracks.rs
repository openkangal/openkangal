// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines along the flow, and the ways of small particles in it.

mod eddies;
mod edge;
mod flight;
mod inlets;
mod ride;
mod sizes;
mod strike;

pub(crate) use eddies::Chance;
pub use eddies::Eddies;
pub use flight::Flight;
pub use inlets::{Entered, Inlet};
pub(crate) use ride::{Hit, Leg, Rider};
pub use sizes::Sizes;
pub use strike::Strike;

use super::near::Near;
use crate::mesh::Bound;
use crate::{Flow, Fluid, Mesh, Place};
pub(crate) use flight::{settling_time, slower};
use glam::DVec3;

/// A small ball carried by the flow without acting back on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    /// m
    pub diameter: f64,
    /// kg/m³
    pub density: f64,
    /// m/s²
    pub gravity: DVec3,
}

/// Where a track ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrackEnd {
    /// It reached a boundary.
    At(Place),
    /// The fluid hardly moves there, or it goes round and round.
    Lingers,
    /// The start lies outside the fluid.
    Outside,
    /// Nothing is left of it: a drop dried away.
    Gone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub points: Vec<DVec3>,
    /// m/s at each point.
    pub speed: Vec<f64>,
    /// s from the start to each point.
    pub time: Vec<f64>,
    /// How often it came back from a wall; not from a side of the box.
    pub bounces: usize,
    pub end: TrackEnd,
}

/// Follows the flow from any place.
pub struct Tracks<'a> {
    mesh: &'a Mesh,
    flow: &'a Flow,
    near: Near,
    /// The pieces of the boundary of each cell: from `first[i]` on.
    first: Vec<u32>,
    pieces: Vec<u32>,
    /// Steps of a track, at most.
    pub steps: usize,
}

impl<'a> Tracks<'a> {
    pub fn new(mesh: &'a Mesh, flow: &'a Flow) -> Tracks<'a> {
        let mut pieces: Vec<u32> = (0..mesh.bounds.len() as u32).collect();
        pieces.sort_by_key(|i| mesh.bounds[*i as usize].cell);
        let first = (0..=mesh.fluid as u32)
            .map(|c| pieces.partition_point(|i| mesh.bounds[*i as usize].cell < c) as u32)
            .collect();
        Tracks {
            mesh,
            flow,
            near: Near::new(mesh.centre[..mesh.fluid].to_vec()),
            first,
            pieces,
            steps: 5000,
        }
    }

    pub(crate) fn mesh(&self) -> &Mesh {
        self.mesh
    }

    pub fn velocity(&self, p: DVec3) -> DVec3 {
        (self.near.weights(p).iter())
            .map(|(c, w)| self.flow.velocity[*c as usize] * *w)
            .sum()
    }

    /// The line the fluid itself follows from `start`; `back` against it.
    pub fn line(&self, start: DVec3, back: bool) -> Track {
        let sign = if back { -1.0 } else { 1.0 };
        self.follow(start, |p, _, step| {
            // The velocity half a step on (midpoint rule).
            let half = p + self.velocity(p) * (0.5 * sign * step);
            self.velocity(half) * sign
        })
    }

    /// The way of a particle that starts with the speed of the fluid.
    pub fn particle(&self, start: DVec3, particle: &Particle, fluid: &Fluid) -> Track {
        let settle = settling_time(particle, fluid);
        let weight = particle.gravity * (1.0 - fluid.density / particle.density);
        self.follow(start, |p, now, step| {
            let around = self.velocity(p);
            let settle = settle / slower(particle, fluid, (around - now).length());
            let kept = (-step / settle).exp();
            let end = around + weight * settle;
            end + (now - end) * kept
        })
    }

    /// `next`: the velocity to go on with, from the place, the present
    /// velocity and the length of the step in time.
    fn follow(&self, start: DVec3, next: impl Fn(DVec3, DVec3, f64) -> DVec3) -> Track {
        let mut out = Track {
            points: vec![start],
            speed: Vec::new(),
            time: vec![0.0],
            bounces: 0,
            end: TrackEnd::Lingers,
        };
        let mut velocity = self.velocity(start);
        out.speed.push(velocity.length());
        let fastest = (self.flow.velocity.iter())
            .map(|u| u.length())
            .fold(0.0, kangal_field::larger);
        if !self.is_inside(start) {
            out.end = TrackEnd::Outside;
            return out;
        }
        let (mut p, mut time) = (start, 0.0);
        for _ in 0..self.steps {
            let Some(cell) = self.near.nearest(p).map(|c| c as usize) else {
                break;
            };
            if let Some(place) = self.crossed(cell, p) {
                out.end = TrackEnd::At(place);
                break;
            }
            let speed = velocity.length();
            if speed < 1e-6 * fastest || fastest == 0.0 {
                break;
            }
            let long = (self.mesh.flat).along(cell, self.mesh.volume[cell], velocity);
            let step = 0.3 * long / speed;
            velocity = next(p, velocity, step);
            p += velocity * step;
            time += step;
            out.points.push(p);
            out.speed.push(velocity.length());
            out.time.push(time);
        }
        out
    }

    fn is_inside(&self, p: DVec3) -> bool {
        self.near.nearest(p).is_some_and(|c| {
            let c = c as usize;
            let size = self.mesh.flat.long(c, self.mesh.volume[c]);
            self.crossed(c, p).is_none() && (p - self.mesh.centre[c]).length() <= 2.0 * size
        })
    }

    /// The pieces of the boundary of a cell.
    fn pieces_of(&self, cell: usize) -> impl Iterator<Item = &Bound> {
        self.numbers_of(cell).map(|i| &self.mesh.bounds[i])
    }

    /// Their numbers.
    fn numbers_of(&self, cell: usize) -> impl Iterator<Item = usize> + '_ {
        let range = self.first[cell] as usize..self.first[cell + 1] as usize;
        self.pieces[range].iter().map(|i| *i as usize)
    }

    /// The boundary of this cell beyond which `p` lies.
    fn crossed(&self, cell: usize, p: DVec3) -> Option<Place> {
        self.pieces_of(cell)
            .filter(|b| (p - self.mesh.bound_centre(b)).dot(b.area) > 0.0)
            .find(|b| self.is_struck(cell, b, p))
            .map(|b| b.place)
    }

    /// Does the piece `own` of `cell` end what comes to `q`, on its plane or beyond?
    fn is_struck(&self, cell: usize, own: &Bound, q: DVec3) -> bool {
        let flat = |b: &Bound| {
            let normal = b.area.normalize_or_zero();
            (self.mesh.bound_centre(b), normal)
        };
        edge::is_in_body(flat(own), self.pieces_of(cell).map(flat), q)
    }
}
