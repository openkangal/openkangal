// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts of the region with rules of their own. Each rule adds its share to
//! the balance of the cells inside; the solver knows nothing else of it.

use crate::blower::FanCurve;
use crate::case::{Axis, ByPlace};
use glam::{DMat3, DVec3};

/// A part of the region.
#[derive(Clone, Debug)]
pub struct Zone {
    pub shape: Shape,
    pub rule: Rule,
}

#[derive(Clone, Debug)]
pub enum Shape {
    Everywhere,
    Box {
        low: DVec3,
        high: DVec3,
    },
    /// A round disc or drum about the line from `from` to `to`.
    Cylinder {
        from: DVec3,
        to: DVec3,
        radius: f64,
    },
    /// Any body: how deep a place lies in it, m, negative outside.
    Body(ByPlace),
}

impl Shape {
    pub fn holds(&self, p: DVec3) -> bool {
        match self {
            Shape::Everywhere => true,
            Shape::Body(depth) => (depth.0)(p) >= 0.0,
            Shape::Box { low, high } => p.cmpge(*low).all() && p.cmple(*high).all(),
            Shape::Cylinder { from, to, radius } => {
                let along = *to - *from;
                let t = (p - *from).dot(along) / along.length_squared();
                (0.0..=1.0).contains(&t) && (p - *from - along * t).length() <= *radius
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    /// The flow is looked at from a frame that turns with the rotor inside:
    /// steady for the rotor, in one position to what stands around it.
    Turning(Axis),
    /// A filter or a packing: loss of pressure per metre
    /// `viscosity * viscous * v + density / 2 * inertial * |v| v`.
    Porous {
        /// 1/m² along x, y and z.
        viscous: DVec3,
        /// 1/m along x, y and z.
        inertial: DVec3,
    },
    /// A fan without blades: raises the pressure by `rise` Pa over
    /// `thickness` m, in `direction`.
    Fan {
        direction: DVec3,
        rise: f64,
        thickness: f64,
    },
    /// The same as [`Rule::Porous`] with losses that go by any directions: a
    /// honeycomb, a plate with holes.
    Guided {
        /// 1/m².
        viscous: DMat3,
        /// 1/m.
        inertial: DMat3,
    },
    /// A fan that raises the pressure by what its curve says for what passes
    /// it.
    FanCurve(FanCurve),
    /// Heat made in the fluid, W/m³.
    Heated(f64),
}

#[cfg(test)]
#[path = "zones_tests.rs"]
mod tests;
