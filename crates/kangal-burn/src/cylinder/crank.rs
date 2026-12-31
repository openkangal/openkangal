// SPDX-License-Identifier: AGPL-3.0-or-later
//! The volume over a piston that a crank and a rod move.

use crate::BurnError;
use std::f64::consts::PI;

/// Lengths in m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crank {
    pub bore: f64,
    pub stroke: f64,
    /// From the crank to the pin of the piston.
    pub rod: f64,
    /// The largest volume over the smallest.
    pub squeeze: f64,
}

impl Crank {
    pub fn check(&self) -> Result<(), BurnError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        for (is_good, what) in [
            (good(self.bore), "the bore"),
            (good(self.stroke), "the stroke"),
            (
                self.rod > 0.5 * self.stroke && self.rod.is_finite(),
                "the rod, which has to be longer than half the stroke",
            ),
            (
                self.squeeze > 1.0 && self.squeeze.is_finite(),
                "the ratio of the volumes",
            ),
        ] {
            if !is_good {
                return Err(BurnError::BadInput(what));
            }
        }
        Ok(())
    }

    /// Of the piston, m².
    pub fn piston(&self) -> f64 {
        0.25 * PI * self.bore * self.bore
    }

    /// Between the top and the bottom, m³.
    pub fn swept(&self) -> f64 {
        self.piston() * self.stroke
    }

    /// At the top, m³.
    pub fn least(&self) -> f64 {
        self.swept() / (self.squeeze - 1.0)
    }

    /// m³
    pub fn volume(&self, angle: f64) -> f64 {
        let half = 0.5 * self.stroke;
        let across = half * angle.sin();
        let down =
            half + self.rod - half * angle.cos() - (self.rod.powi(2) - across.powi(2)).sqrt();
        self.least() + self.piston() * down
    }

    /// How the volume grows with the angle, m³/rad.
    pub fn slope(&self, angle: f64) -> f64 {
        let half = 0.5 * self.stroke;
        let (s, c) = angle.sin_cos();
        let leans = (self.rod.powi(2) - (half * s).powi(2)).sqrt();
        self.piston() * half * s * (1.0 + half * c / leans)
    }

    /// The part of the sleeve that the piston leaves free, m².
    pub fn sleeve(&self, volume: f64) -> f64 {
        4.0 * (volume - self.least()) / self.bore
    }
}
