// SPDX-License-Identifier: AGPL-3.0-or-later
//! The arm that turns a craft back when it heels, over the angle.

use crate::craft::Craft;
use crate::skin::axes_of;
use crate::FloatError;
use glam::{DVec2, DVec3};

/// A craft that is heeled about a line along it.
#[derive(Clone, Debug)]
pub struct Heeling<'a> {
    pub craft: &'a Craft,
    /// The way up when it stands upright, and along it, square to that.
    pub up: DVec3,
    pub along: DVec3,
    /// Its ends go up and down as they want; else they are held level.
    pub trims: bool,
}

/// At an angle of heel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arm {
    /// rad
    pub heel: f64,
    pub trim: f64,
    /// Above 0 it turns the craft back.
    pub arm: f64,
    pub up: DVec3,
    pub level: f64,
}

impl Arm {
    /// How deep a point lies under water.
    pub fn depth(&self, point: DVec3) -> f64 {
        self.level - self.up.dot(point)
    }
}

impl Heeling<'_> {
    /// To the side it heels to.
    fn side(&self) -> DVec3 {
        self.up.cross(self.along)
    }

    /// The arm at `heel`, the search for the trim starting at `trim`.
    pub fn at(&self, heel: f64, trim: f64) -> Result<Arm, FloatError> {
        let (sin, cos) = heel.sin_cos();
        let tall = self.up * cos - self.side() * sin;
        let across = self.side() * cos + self.up * sin;
        let length = self.craft.length();
        let mut trim = trim;
        for _ in 0..200 {
            let up = tall * trim.cos() + self.along * trim.sin();
            let l = self.craft.lying(up)?;
            let aside = l.below.middle - l.middle;
            let ahead = self.along * trim.cos() - tall * trim.sin();
            let off = aside.dot(ahead);
            if !self.trims || off.abs() < 1e-10 * length {
                return Ok(Arm {
                    heel,
                    trim,
                    arm: aside.dot(across),
                    up,
                    level: l.level,
                });
            }
            let own = DVec2::from(axes_of(up).map(|a| a.dot(ahead)));
            let holds = own.dot(l.holds * own);
            // Down in what is stored, also where the trim does not hold by itself.
            trim += (off / holds.abs().max(1e-9 * length)).clamp(-0.1, 0.1);
        }
        Err(FloatError::NoRest)
    }

    /// The arms at `heels`, in their order.
    pub fn over(&self, heels: &[f64]) -> Result<Vec<Arm>, FloatError> {
        let mut trim = 0.0;
        let one = |heel: &f64| {
            let arm = self.at(*heel, trim)?;
            trim = arm.trim;
            Ok(arm)
        };
        heels.iter().map(one).collect()
    }

    /// The heel between two arms at which `of` passes 0, by halving.
    pub fn between(
        &self,
        low: &Arm,
        high: &Arm,
        of: impl Fn(&Arm) -> f64,
    ) -> Result<Arm, FloatError> {
        let (mut low, mut high) = (*low, *high);
        let begins = of(&low) > 0.0;
        while high.heel - low.heel > 1e-9 {
            let middle = self.at(0.5 * (low.heel + high.heel), low.trim)?;
            if (of(&middle) > 0.0) == begins {
                low = middle;
            } else {
                high = middle;
            }
        }
        Ok(high)
    }
}
