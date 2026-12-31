// SPDX-License-Identifier: AGPL-3.0-or-later
//! Angle and thickness of a wound layer by the radius. A stretched fibre keeps
//! `r sin a`, which is the least radius it reaches.

use crate::error::WoundError;
use std::f64::consts::{FRAC_PI_2, TAU};

/// A band of fibres that touches the opening with its edge, on a body whose
/// cylinder has the radius `cylinder`. mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub cylinder: f64,
    pub opening: f64,
    pub width: f64,
}

impl Band {
    pub fn check(&self) -> Result<(), WoundError> {
        let all = [self.cylinder, self.opening, self.width];
        if !all.iter().all(|v| *v > 0.0 && v.is_finite()) {
            return Err(WoundError::bad(
                "the radius of the body, of the opening and the width of the band have to be \
                 above 0",
            ));
        }
        if self.opening + self.width >= self.cylinder {
            return Err(WoundError::bad(
                "the opening with the band beside it has to be smaller than the body",
            ));
        }
        Ok(())
    }

    /// The least radius the middle of the band reaches.
    pub fn middle(&self) -> f64 {
        self.opening + 0.5 * self.width
    }

    /// Between the middle of the band and the meridian on the cylinder.
    pub fn angle(&self) -> f64 {
        (self.middle() / self.cylinder).asin()
    }

    /// Every fibre of the band lies along its own free way; how much of them crosses
    /// a circle of radius `r`.
    fn crosses(&self, r: f64) -> f64 {
        let outer = (self.opening + self.width).min(r);
        (outer / r).asin() - (self.opening / r).asin()
    }

    /// The thickness at the radius `r` over that on the cylinder, both signs of the
    /// angle together; 0 inside the opening.
    pub fn thicker(&self, r: f64) -> f64 {
        match r > self.opening {
            true => self.crosses(r) / self.crosses(self.cylinder),
            false => 0.0,
        }
    }

    /// The mean angle between the fibres and the meridian at `r`, each fibre by its
    /// length there; `None` inside the opening.
    pub fn mean_angle(&self, r: f64) -> Option<f64> {
        let crosses = (r > self.opening).then(|| self.crosses(r))?;
        let wide = self.width.min(r - self.opening);
        Some((wide / r / crosses).min(1.0).acos())
    }

    /// Where it is thickest, and how many times.
    pub fn thickest(&self) -> (f64, f64) {
        let r = self.opening + self.width;
        (r, self.thicker(r))
    }

    /// Of a layer wound round and round on the cylinder.
    pub fn hoop_angle(&self) -> f64 {
        FRAC_PI_2 - (self.width / (TAU * self.cylinder)).atan()
    }
}
