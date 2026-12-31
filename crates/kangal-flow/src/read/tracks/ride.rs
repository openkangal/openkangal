// SPDX-License-Identifier: AGPL-3.0-or-later
//! What goes along with a grain on its way: it is told of every step and every wall, and may
//! change the grain (docs/design/flow-sprays.md).

use super::{Particle, Strike};
use glam::DVec3;

/// A step of a grain through one cell.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Leg {
    pub cell: usize,
    /// Where it began.
    pub at: DVec3,
    /// The velocity of the fluid that the grain felt, with its eddies.
    pub around: DVec3,
    /// Its velocity at the start, and at the end as drag and weight alone make it.
    pub before: DVec3,
    pub after: DVec3,
    /// The velocity it goes on with: where it slides along a wall, without the part into it.
    pub goes: DVec3,
    /// s.
    pub time: f64,
    /// Its weight less that of the fluid it stands in, for each kg of it, m/s².
    pub weight: DVec3,
}

/// Where a grain meets a wall.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    /// The number of the piece in `Mesh::bounds`.
    pub bound: usize,
    /// Square to the piece, out of the fluid.
    pub out: DVec3,
    pub velocity: DVec3,
}

pub(crate) trait Rider {
    /// A step: the grain and the velocity to go on with; `None` when nothing is left of it.
    fn flown(&mut self, leg: &Leg, grain: Particle) -> Option<(Particle, DVec3)>;

    /// The velocity after a wall that does as `strike` says; `None`: it stays there.
    fn struck(&mut self, hit: &Hit, grain: &Particle, strike: Strike) -> Option<DVec3>;
}

/// A grain that stays as it is and whose way alone counts.
pub(crate) struct Alone;

impl Rider for Alone {
    fn flown(&mut self, leg: &Leg, grain: Particle) -> Option<(Particle, DVec3)> {
        Some((grain, leg.goes))
    }

    fn struck(&mut self, hit: &Hit, _: &Particle, strike: Strike) -> Option<DVec3> {
        strike.after(hit.velocity, hit.out)
    }
}
