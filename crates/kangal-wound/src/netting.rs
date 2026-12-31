// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first size of a vessel: the fibres alone carry the pressure.

use crate::error::WoundError;

/// Thicknesses on the cylinder, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Netting {
    /// Wound over the ends, both signs of the angle together.
    pub helical: f64,
    pub hoop: f64,
}

impl Netting {
    /// `pressure` inside and `strength` of the layer along its fibres, MPa.
    pub fn of(
        pressure: f64,
        radius: f64,
        strength: f64,
        angle: f64,
    ) -> Result<Netting, WoundError> {
        let above = [pressure, radius, strength].iter().all(|v| *v > 0.0);
        if !above || !(0.0..1.5).contains(&angle) {
            return Err(WoundError::bad(
                "the pressure, the radius or the strength cannot be used",
            ));
        }
        let one = pressure * radius / (2.0 * strength);
        let hoop = one * (2.0 - angle.tan().powi(2));
        if hoop < 0.0 {
            return Err(WoundError::bad(
                "wound steeper than 54.7 degrees the layers over the ends carry too little \
                 along: the opening is too large for this way",
            ));
        }
        Ok(Netting {
            helical: one / angle.cos().powi(2),
            hoop,
        })
    }
}
