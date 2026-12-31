// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nothing goes through a wall. The pressure at a wall keeps the liquid off
//! it, but a parcel that is hit hard, or pressed between a wheel and a box,
//! can be stronger than that. So the way of every step is looked at too.

use crate::walls::{Pose, Wall, WallGrid};
use glam::DVec3;

/// A parcel is held so far off the wall it ran against, as a part of the
/// spacing: never on it, so that it always has a side.
const OFF: f64 = 0.01;
/// In a corner it runs against one wall after the other.
const ROUNDS: usize = 6;

/// The walls at the start and at the end of a step.
pub(super) struct Way<'a> {
    pub walls: &'a [Wall],
    pub grids: &'a [WallGrid],
    pub before: &'a [Pose],
    pub after: &'a [Pose],
    /// s, at its end.
    pub time: f64,
    pub spacing: f64,
}

impl Way<'_> {
    /// Where a parcel gets that wants to go from `from` to `to`, and how fast
    /// it is there: `velocity` without what led into a wall.
    pub fn held(&self, from: DVec3, to: DVec3, velocity: DVec3) -> (DVec3, DVec3) {
        let (mut at, mut velocity) = (to, velocity);
        for _ in 0..ROUNDS {
            let mut free = true;
            for w in 0..self.walls.len() {
                if let Some((place, normal)) = self.against(w, from, at) {
                    free = false;
                    at = place;
                    let own = velocity - self.walls[w].velocity(place, self.time);
                    velocity -= normal * own.dot(normal).min(0.0);
                }
            }
            if free {
                return (at, velocity);
            }
        }
        // Shut in between walls. One that stands is stronger than one that
        // moves: the liquid stays in the box, and the wheel goes over it.
        let stands = |w: usize| self.before[w] == self.after[w];
        match (0..self.walls.len()).any(|w| stands(w) && self.against(w, from, at).is_some()) {
            true => (from, DVec3::ZERO),
            false => (at, velocity),
        }
    }

    /// Where the way from `from` to `to` ends at wall `w`, and its normal
    /// there; nothing when it does not go through.
    fn against(&self, w: usize, from: DVec3, to: DVec3) -> Option<(DVec3, DVec3)> {
        if !self.walls[w].is_there(self.time) {
            return None;
        }
        let (before, after) = (&self.before[w], &self.after[w]);
        let (a, b) = (before.back(from), after.back(to));
        let hit = self.grids[w].crossing(a, b)?;
        // As far along the wall as it wanted, but off it.
        let deep = (b - a).dot(hit.normal) * (1.0 - hit.part);
        let off = OFF * self.spacing;
        let place = b + hit.normal * (off - deep);
        // Around an edge that place may be behind the next triangle.
        let place = match self.grids[w].crossing(a, place) {
            Some(_) => {
                a + (b - a) * hit.part + hit.normal * off.min(-(b - a).dot(hit.normal) * hit.part)
            }
            None => place,
        };
        Some((after.out(place), after.turn * hit.normal))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Chance;
    use crate::walls::Motion;

    /// A closed box from -1 to 1 in the sizes `half` about the origin.
    fn block(half: DVec3) -> Wall {
        let corner = |i: u32| {
            let side = |k: u32| if i >> k & 1 == 1 { 1.0 } else { -1.0 };
            DVec3::new(side(0), side(1), side(2)) * half
        };
        let quads = [
            [0, 1, 3, 2],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 3, 7, 5],
        ];
        Wall {
            points: (0..8).map(corner).collect(),
            triangles: (quads.iter())
                .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
                .collect(),
            ..Wall::default()
        }
    }

    /// Parcels that are thrown about far harder than a liquid would, beside a
    /// bar that turns so close to the box that it shuts them in, stay in it.
    #[test]
    fn a_closed_box_loses_nothing() {
        let bar = Wall {
            motion: Motion::Turns {
                point: DVec3::ZERO,
                axis: DVec3::Y,
                speed: 5.0,
            },
            ..block(DVec3::new(0.999, 0.5, 0.1))
        };
        let walls = [block(DVec3::ONE), bar];
        let grids = [0, 1].map(|w| WallGrid::new(&walls[w], 0.26));
        let (spacing, dt) = (0.1, 0.004);
        let mut chance = Chance::new(5);
        let mut all: Vec<DVec3> = (0..200)
            .map(|_| 0.9 * chance.shift() * DVec3::new(1.0, 1.0, 0.1) + 0.5 * DVec3::Z)
            .collect();
        let mut stopped = 0;
        for i in 0..1500 {
            let time = dt * f64::from(i + 1);
            let at = |time: f64| [0, 1].map(|w| walls[w].pose(time));
            let (before, after) = (at(time - dt), at(time));
            let way = Way {
                walls: &walls,
                grids: &grids,
                before: &before,
                after: &after,
                time,
                spacing,
            };
            for p in &mut all {
                let to = *p + 0.05 * chance.shift();
                let velocity = (to - *p) / dt;
                let (place, own) = way.held(*p, to, velocity);
                stopped += usize::from(own != velocity);
                *p = place;
                assert!(p.abs().max_element() < 1.0, "{i}: {p}");
            }
        }
        assert!(stopped > 1000, "{stopped}");
    }

    /// It goes on along the wall it runs against, and with it when it moves.
    #[test]
    fn what_runs_against_a_wall_goes_on_along_it() {
        let walls = [Wall {
            motion: Motion::Slides {
                velocity: DVec3::Z * 0.5,
            },
            ..block(DVec3::ONE)
        }];
        let grids = [WallGrid::new(&walls[0], 0.26)];
        let poses = [0.0, 0.01].map(|t| [walls[0].pose(t)]);
        let way = Way {
            walls: &walls,
            grids: &grids,
            before: &poses[0],
            after: &poses[1],
            time: 0.01,
            spacing: 0.1,
        };
        let from = DVec3::new(0.2, 0.1, 1.001);
        let to = DVec3::new(0.22, 0.1, 0.99);
        let (at, velocity) = way.held(from, to, DVec3::new(2.0, 0.0, -1.1));
        assert!(at.distance(DVec3::new(0.22, 0.1, 1.006)) < 1e-9, "{at}");
        assert!(velocity.distance(DVec3::new(2.0, 0.0, 0.5)) < 1e-9);
    }
}
