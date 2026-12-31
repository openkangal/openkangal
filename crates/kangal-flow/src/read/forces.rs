// SPDX-License-Identifier: AGPL-3.0-or-later
//! The force of the fluid on faces.

use crate::{Flow, Fluid, Place};
use glam::DVec3;

/// What the fluid does to a set of faces.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Force {
    /// By the pressure, N.
    pub pressure: DVec3,
    /// By friction, N.
    pub friction: DVec3,
    /// Of both about the given point, N m.
    pub moment: DVec3,
    /// m²
    pub area: f64,
}

impl Force {
    pub fn total(&self) -> DVec3 {
        self.pressure + self.friction
    }

    /// A share of the force over the pressure of the motion and an area, as
    /// drag and lift are given.
    pub fn number(&self, along: DVec3, fluid: &Fluid, speed: f64, area: f64) -> f64 {
        self.total().dot(along.normalize_or_zero()) / (0.5 * fluid.density * speed * speed * area)
    }
}

impl Flow {
    /// The force on the walls for which `wanted` says so.
    pub fn force(&self, wanted: impl Fn(Place) -> bool, about: DVec3) -> Force {
        let mut out = Force::default();
        for w in self.walls.iter().filter(|w| wanted(w.place)) {
            let push = w.area * w.pressure;
            let pull = w.shear * w.area.length();
            out.pressure += push;
            out.friction += pull;
            out.moment += (w.centre - about).cross(push + pull);
            out.area += w.area.length();
        }
        out
    }

    /// Heat from these walls into the fluid, W.
    pub fn wall_heat(&self, wanted: impl Fn(Place) -> bool) -> f64 {
        (self.walls.iter().filter(|w| wanted(w.place)))
            .map(|w| w.heat * w.area.length())
            .sum()
    }
}
