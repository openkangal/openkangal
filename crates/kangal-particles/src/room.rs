// SPDX-License-Identifier: AGPL-3.0-or-later
//! The box everything happens in. What leaves it is gone.

use glam::DVec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub lo: DVec3,
    pub hi: DVec3,
}

impl Room {
    /// Around nothing.
    pub const EMPTY: Room = Room {
        lo: DVec3::INFINITY,
        hi: DVec3::NEG_INFINITY,
    };

    pub fn around(points: impl IntoIterator<Item = DVec3>) -> Room {
        let grow = |r: Room, p: DVec3| Room {
            lo: r.lo.min(p),
            hi: r.hi.max(p),
        };
        points.into_iter().fold(Room::EMPTY, grow)
    }

    #[must_use]
    pub fn grown(self, by: f64) -> Room {
        Room {
            lo: self.lo - by,
            hi: self.hi + by,
        }
    }

    pub fn size(&self) -> DVec3 {
        self.hi - self.lo
    }

    pub fn has(&self, p: DVec3) -> bool {
        p.cmpge(self.lo).all() && p.cmple(self.hi).all()
    }

    pub fn is_usable(&self) -> bool {
        self.lo.is_finite() && self.hi.is_finite() && self.lo.cmplt(self.hi).all()
    }
}
