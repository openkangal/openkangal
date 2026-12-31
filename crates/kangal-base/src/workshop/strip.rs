// SPDX-License-Identifier: AGPL-3.0-or-later
//! A trial strip: its length is measured, it is bent, and its legs are
//! measured outside. What they are longer together is the deduction.

use super::{set_back, Legs};
use std::f64::consts::PI;

/// What was read off the strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub thickness: f64,
    /// Inside, as it was measured: in air the die makes it, not the punch.
    pub radius: f64,
    /// How far each bend turned, radians.
    pub angle: f64,
    /// Bends all alike.
    pub bends: usize,
    /// Of the strip before bending, mm.
    pub flat: f64,
    /// All legs together, each measured outside to the sharp corner, mm.
    pub legs: f64,
    /// How far one reading may be off, mm.
    pub reading: f64,
}

/// What the strip says of one bend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tried {
    pub length: f64,
    pub deduction: f64,
    pub factor: f64,
    /// How far the readings leave the K factor open, to either side.
    pub open: f64,
}

impl Strip {
    /// `None`: a size is missing, or the bends turn so far that their legs
    /// have no corner outside.
    pub fn read(&self) -> Option<Tried> {
        let sizes = [self.thickness, self.angle, self.flat, self.legs];
        let good = sizes.iter().all(|v| v.is_finite() && *v > 0.0);
        if !good || !(self.radius >= 0.0) || self.bends == 0 || self.angle > PI - 1e-3 {
            return None;
        }
        let n = self.bends as f64;
        let s = set_back(self.thickness, self.radius, self.angle, Legs::Sharp);
        let length = (self.flat - (self.legs - 2.0 * n * s)) / n;
        Some(Tried {
            length,
            deduction: 2.0 * s - length,
            factor: (length / self.angle - self.radius) / self.thickness,
            // The strip and its n + 1 legs, each read once.
            open: self.reading.abs() * (n + 2.0).sqrt() / (n * self.angle * self.thickness),
        })
    }
}
