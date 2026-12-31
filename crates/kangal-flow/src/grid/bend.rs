// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines around an axis: x, y and z of the lines are the distance from the axis,
//! the angle, and the way along it.

use super::polyhedron::Patch;
use crate::mesh::Sector;
use crate::region::Around;
use glam::{DMat3, DVec3};

#[derive(Clone, Copy, Debug)]
pub(super) struct Bend {
    through: DVec3,
    axis: DVec3,
    /// Where the angle is zero, and a quarter turn further.
    zero: DVec3,
    quarter: DVec3,
    pub angle: f64,
}

impl Bend {
    pub fn new(a: &Around) -> Bend {
        let axis = a.axis.normalize();
        let zero = (a.from - axis * a.from.dot(axis))
            .try_normalize()
            .unwrap_or(axis.any_orthonormal_vector());
        Bend {
            through: a.through,
            axis,
            zero,
            quarter: axis.cross(zero),
            angle: a.angle,
        }
    }

    pub fn room(&self, p: DVec3) -> DVec3 {
        let out = self.zero * p.y.cos() + self.quarter * p.y.sin();
        self.through + out * p.x + self.axis * p.z
    }

    /// The size of a box of the lines about `middle`, m.
    pub fn size(&self, middle: DVec3, size: DVec3) -> DVec3 {
        DVec3::new(size.x, size.y * middle.x, size.z)
    }

    /// How the sides meet, for faces from this number on.
    pub fn sector(&self, first: usize) -> Sector {
        Sector {
            first,
            turn: DMat3::from_axis_angle(self.axis, self.angle),
            about: self.through,
        }
    }

    /// A piece of one side where it lies on the other: from the low angle to the
    /// high one, or back.
    pub fn across(&self, patch: Patch, up: bool) -> Patch {
        let by = if up { self.angle } else { -self.angle };
        patch.moved(DMat3::from_axis_angle(self.axis, by), self.through)
    }
}
