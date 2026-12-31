// SPDX-License-Identifier: AGPL-3.0-or-later
//! Simple walls with an exact distance.

use crate::region::{Nearest, Walls};
use glam::DVec3;

const FAR: f64 = 1e30;

/// Nothing stands in the way.
pub struct NoWalls;

impl Walls for NoWalls {
    fn nearest(&self, p: DVec3) -> Nearest {
        Nearest {
            distance: FAR,
            point: p,
            face: 0,
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        (DVec3::splat(FAR), DVec3::splat(-FAR))
    }
}

/// An endless round rod; the fluid is around it.
#[derive(Clone, Copy, Debug)]
pub struct Rod {
    pub through: DVec3,
    /// Unit.
    pub along: DVec3,
    pub radius: f64,
    pub face: u32,
}

/// An endless round bore; the fluid is inside.
#[derive(Clone, Copy, Debug)]
pub struct Bore(pub Rod);

impl Rod {
    fn way(&self, p: DVec3) -> (DVec3, f64) {
        let from = p - self.through;
        let out = from - self.along * from.dot(self.along);
        let r = out.length();
        let unit = if r > 0.0 {
            out / r
        } else {
            self.along.any_orthonormal_vector()
        };
        (p + unit * (self.radius - r), r)
    }
}

impl Walls for Rod {
    fn nearest(&self, p: DVec3) -> Nearest {
        let (point, r) = self.way(p);
        Nearest {
            distance: r - self.radius,
            point,
            face: self.face,
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        // Without end along its axis: the caller's box limits it.
        let r = DVec3::splat(self.radius) + self.along.abs() * FAR;
        (self.through - r, self.through + r)
    }
}

impl Walls for Bore {
    fn nearest(&self, p: DVec3) -> Nearest {
        let mut n = self.0.nearest(p);
        n.distance = -n.distance;
        n
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        self.0.bounds()
    }
}

/// A ball in the fluid.
#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub centre: DVec3,
    pub radius: f64,
    pub face: u32,
}

impl Walls for Ball {
    fn nearest(&self, p: DVec3) -> Nearest {
        let out = (p - self.centre).try_normalize().unwrap_or(DVec3::X);
        Nearest {
            distance: (p - self.centre).length() - self.radius,
            point: self.centre + out * self.radius,
            face: self.face,
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        let r = DVec3::splat(self.radius);
        (self.centre - r, self.centre + r)
    }
}

/// A box of material in the fluid, square to the axes. Its faces are numbered
/// from `face` on: low x, high x, low y, high y, low z, high z.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub low: DVec3,
    pub high: DVec3,
    pub face: u32,
}

impl Walls for Block {
    fn nearest(&self, p: DVec3) -> Nearest {
        let point = p.clamp(self.low, self.high);
        if point != p {
            let away = p - point;
            let axis = (0..3)
                .max_by(|&a, &b| away[a].abs().total_cmp(&away[b].abs()))
                .unwrap_or(0);
            return Nearest {
                distance: away.length(),
                point,
                face: self.face + 2 * axis as u32 + u32::from(away[axis] > 0.0),
            };
        }
        let depth = |s: usize| {
            if s % 2 == 0 {
                p[s / 2] - self.low[s / 2]
            } else {
                self.high[s / 2] - p[s / 2]
            }
        };
        let side = (0..6)
            .min_by(|&a, &b| depth(a).total_cmp(&depth(b)))
            .unwrap_or(0);
        let mut point = p;
        point[side / 2] = if side % 2 == 0 { self.low } else { self.high }[side / 2];
        Nearest {
            distance: -depth(side),
            point,
            face: self.face + side as u32,
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        (self.low, self.high)
    }
}

/// Several walls at once: material wherever one of them has it.
pub struct Joined(pub Vec<Box<dyn Walls>>);

impl Walls for Joined {
    fn nearest(&self, p: DVec3) -> Nearest {
        (self.0.iter().map(|w| w.nearest(p)))
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
            .unwrap_or_else(|| NoWalls.nearest(p))
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        (self.0.iter().map(|w| w.bounds()))
            .fold(NoWalls.bounds(), |a, b| (a.0.min(b.0), a.1.max(b.1)))
    }
}
