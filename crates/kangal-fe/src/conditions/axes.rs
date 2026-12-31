// SPDX-License-Identifier: AGPL-3.0-or-later
//! The axis of a cylinder or a rotation, and the local axis systems in
//! which displacements and stiffnesses are given. Design:
//! `docs/design/fe-conditions.md`.

use super::vector::{cross, dot, norm, scale, sub, unit, M3, V3};
use super::ConditionError;

/// A line in space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    pub(crate) point: [f64; 3],
    /// Length one.
    pub(crate) direction: [f64; 3],
}

impl Axis {
    /// The line through `point` along `direction` (any length but zero).
    pub fn new(point: [f64; 3], direction: [f64; 3]) -> Result<Axis, ConditionError> {
        match unit(direction) {
            Some(direction) if point.iter().all(|x| x.is_finite()) => Ok(Axis { point, direction }),
            _ => Err(ConditionError::BadValue("the axis")),
        }
    }

    /// The vector from the axis to `p`, perpendicular to the axis.
    pub(crate) fn arm(&self, p: V3) -> V3 {
        let d = sub(p, self.point);
        sub(d, scale(self.direction, dot(d, self.direction)))
    }

    /// `arm` as a unit vector; `None` on the axis (to rounding).
    pub(crate) fn radial(&self, p: V3) -> Option<V3> {
        let arm = self.arm(p);
        let size = norm(p).max(norm(self.point));
        if norm(arm) <= 1e-9 * size {
            return None;
        }
        unit(arm)
    }
}

/// Directions 1, 2 and 3 at each point of space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AxisSystem {
    /// The same three unit vectors everywhere.
    Cartesian([[f64; 3]; 3]),
    /// Radial, tangential and axial.
    Cylindrical(Axis),
}

impl AxisSystem {
    /// The axes x, y and z of the part.
    pub const GLOBAL: AxisSystem =
        AxisSystem::Cartesian([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);

    /// Direction 1 along `x`, direction 2 in the plane of `x` and `y` on
    /// the side of `y`.
    pub fn cartesian(x: [f64; 3], y: [f64; 3]) -> Result<AxisSystem, ConditionError> {
        let bad = ConditionError::BadValue("the axis system");
        let (Some(a), Some(y)) = (unit(x), unit(y)) else {
            return Err(bad);
        };
        let c = cross(a, y);
        if !(norm(c) > 1e-6) {
            return Err(bad);
        }
        let c = scale(c, 1.0 / norm(c));
        Ok(AxisSystem::Cartesian([a, cross(c, a), c]))
    }

    /// The three unit vectors at `p`; `None` on the axis of a cylindrical
    /// system.
    pub(crate) fn at(&self, p: V3) -> Option<M3> {
        match self {
            AxisSystem::Cartesian(m) => Some(*m),
            AxisSystem::Cylindrical(axis) => {
                let r = axis.radial(p)?;
                Some([r, cross(axis.direction, r), axis.direction])
            }
        }
    }
}
