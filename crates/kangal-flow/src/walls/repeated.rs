// SPDX-License-Identifier: AGPL-3.0-or-later
//! One blade of a wheel for all of them.

use crate::{Nearest, Walls};
use glam::{DMat3, DVec3};

/// Walls that stand around an axis again and again. Those given have to be the
/// ones nearest to the places between half a step before and half a step after
/// them; material wherever one of three neighbours has it.
pub struct Repeated<W> {
    pub walls: W,
    /// A point of the axis.
    pub about: DVec3,
    /// To the next one and back.
    turn: [DMat3; 2],
}

impl<W: Walls> Repeated<W> {
    /// `count` around the whole axis.
    pub fn new(walls: W, about: DVec3, axis: DVec3, count: u32) -> Repeated<W> {
        let step = std::f64::consts::TAU / f64::from(count.max(1));
        let axis = axis.normalize();
        Repeated {
            walls,
            about,
            turn: [step, -step].map(|a| DMat3::from_axis_angle(axis, a)),
        }
    }

    fn turned(&self, p: DVec3, by: &DMat3) -> DVec3 {
        *by * (p - self.about) + self.about
    }
}

impl<W: Walls> Walls for Repeated<W> {
    fn nearest(&self, p: DVec3) -> Nearest {
        let mut best = self.walls.nearest(p);
        for (there, back) in [(0, 1), (1, 0)] {
            let mut n = self.walls.nearest(self.turned(p, &self.turn[there]));
            if n.distance < best.distance {
                n.point = self.turned(n.point, &self.turn[back]);
                best = n;
            }
        }
        best
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        let (low, high) = self.walls.bounds();
        let far = (0..8)
            .map(|c| {
                let pick = |a: usize| if c >> a & 1 == 1 { high[a] } else { low[a] };
                (DVec3::new(pick(0), pick(1), pick(2)) - self.about).length()
            })
            .fold(0.0, kangal_field::larger);
        (self.about - far, self.about + far)
    }
}
