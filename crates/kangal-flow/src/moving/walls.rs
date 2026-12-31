// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls that stand elsewhere than they were drawn, and a room whose lines stay.

use crate::region::{Nearest, Walls};
use glam::{DMat3, DVec3};

/// Where a stiff body stands: turned about a point, then shifted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub turn: DMat3,
    pub about: DVec3,
    pub shift: DVec3,
}

impl Pose {
    pub const DRAWN: Pose = Pose {
        turn: DMat3::IDENTITY,
        about: DVec3::ZERO,
        shift: DVec3::ZERO,
    };

    /// Where a point of the body as drawn now is.
    pub fn place(&self, drawn: DVec3) -> DVec3 {
        self.turn * (drawn - self.about) + self.about + self.shift
    }

    /// Where a point that is here now was drawn.
    pub fn drawn(&self, place: DVec3) -> DVec3 {
        self.turn.transpose() * (place - self.about - self.shift) + self.about
    }
}

/// Walls in a pose.
pub struct Posed<'a> {
    pub walls: &'a dyn Walls,
    pub pose: Pose,
}

impl Walls for Posed<'_> {
    fn nearest(&self, p: DVec3) -> Nearest {
        let own = self.walls.nearest(self.pose.drawn(p));
        Nearest {
            point: self.pose.place(own.point),
            ..own
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        let (low, high) = self.walls.bounds();
        let corner = |c: usize| {
            let far = [0, 1, 2].map(|k| [low, high][c >> k & 1][k]);
            self.pose.place(DVec3::from(far))
        };
        let start = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        (0..8)
            .map(corner)
            .fold(start, |a, p| (a.0.min(p), a.1.max(p)))
    }
}

/// Walls in a frame that stays while they move, so that the cells away from them stay the
/// same.
pub struct Framed<'a> {
    pub walls: &'a dyn Walls,
    pub low: DVec3,
    pub high: DVec3,
}

impl Walls for Framed<'_> {
    fn nearest(&self, p: DVec3) -> Nearest {
        self.walls.nearest(p)
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        (self.low, self.high)
    }
}
