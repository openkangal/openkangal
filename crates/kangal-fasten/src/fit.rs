// SPDX-License-Identifier: AGPL-3.0-or-later
//! Interference fits of round parts by Lamé's formulas: the pressure, what
//! the fit holds, the stresses, and the difference of temperature to put it
//! together. Design: `docs/design/fastening.md`, "Fits".

use crate::error::{check, not_negative, positive, FastenError};
use std::f64::consts::PI;

/// One of the two parts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Side {
    /// Its free diameter: the bore of the shaft (0 for a full one), the
    /// outside of the hub, mm.
    pub free: f64,
    pub young: f64,
    pub poisson: f64,
    /// Expansion by heat, 1/K.
    pub expansion: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Diameter and length of the joint, mm.
    pub diameter: f64,
    pub length: f64,
    /// Diameter of the shaft less that of the bore before joining, mm.
    pub interference: f64,
    /// Roughness (Rz) of shaft and bore, mm, both together: a part of it
    /// is pressed flat.
    pub roughness: f64,
    pub shaft: Side,
    pub hub: Side,
    pub friction: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitted {
    /// The interference that is left once the surfaces are smooth, mm.
    pub works: f64,
    pub pressure: f64,
    /// What friction holds along the axis (N) or about it (N·mm).
    pub force: f64,
    pub torque: f64,
    /// Tangential stress in the bore of the hub, and at the inside of the
    /// shaft (its surface when it is full).
    pub hub: f64,
    pub shaft: f64,
    /// Equivalent stress of von Mises in the bore of the hub.
    pub equivalent: f64,
}

/// The part of the roughness that is pressed flat: DIN 7190-1:2017. The
/// edition of 2001 had 0.8, which gives less pressure and so less stress.
const SMOOTHED: f64 = 0.4;

impl Fit {
    /// How much each part gives way for each MPa, as a part of the diameter,
    /// both ends free.
    fn giving(&self) -> Result<[f64; 2], FastenError> {
        let d = positive(self.diameter, "the diameter of a fit")?;
        let (inner, outer) = (self.shaft.free, self.hub.free);
        check(
            (0.0..d).contains(&inner) && outer > d && outer.is_finite(),
            "a bore below and an outside above the diameter of the fit",
        )?;
        for side in [&self.shaft, &self.hub] {
            positive(side.young, "a modulus of elasticity")?;
            check(
                (0.0..0.5).contains(&side.poisson),
                "a number of Poisson from 0 to 0.5",
            )?;
        }
        let (s, h) = ((inner / d).powi(2), (d / outer).powi(2));
        Ok([
            ((1.0 + s) / (1.0 - s) - self.shaft.poisson) / self.shaft.young,
            ((1.0 + h) / (1.0 - h) + self.hub.poisson) / self.hub.young,
        ])
    }

    pub fn joined(&self) -> Result<Fitted, FastenError> {
        let giving = self.giving()?;
        let length = positive(self.length, "the length of a fit")?;
        let friction = not_negative(self.friction, "the friction of a fit")?;
        let rough = not_negative(self.roughness, "the roughness of a fit")?;
        check(self.interference.is_finite(), "an interference")?;
        let works = (self.interference - SMOOTHED * rough).max(0.0);
        let pressure = works / self.diameter / (giving[0] + giving[1]);
        let (s, h) = (
            (self.shaft.free / self.diameter).powi(2),
            (self.diameter / self.hub.free).powi(2),
        );
        let hub = pressure * (1.0 + h) / (1.0 - h);
        // At the surface of a full shaft all stresses are the pressure.
        let shaft = if s > 0.0 {
            -2.0 * pressure / (1.0 - s)
        } else {
            -pressure
        };
        let force = friction * pressure * PI * self.diameter * length;
        Ok(Fitted {
            works,
            pressure,
            force,
            torque: 0.5 * self.diameter * force,
            hub,
            shaft,
            equivalent: (hub * hub + hub * pressure + pressure * pressure).sqrt(),
        })
    }

    /// The interference that gives this pressure, mm.
    pub fn interference_for(&self, pressure: f64) -> Result<f64, FastenError> {
        let giving = self.giving()?;
        let pressure = not_negative(pressure, "the pressure of a fit")?;
        Ok(pressure * self.diameter * (giving[0] + giving[1]) + SMOOTHED * self.roughness)
    }

    /// How much warmer than the shaft the hub must be to slip on with this
    /// play, K. The shaft may be cooled for a part of it.
    pub fn warmer(&self, play: f64) -> Result<f64, FastenError> {
        let expansion = positive(self.hub.expansion, "the expansion of the hub")?;
        let d = positive(self.diameter, "the diameter of a fit")?;
        let play = not_negative(play, "the play while joining")?;
        Ok((self.interference + play).max(0.0) / (expansion * d))
    }

    /// The interference when shaft and hub are this much warmer than when
    /// they were measured: a hub that expands more lets go.
    pub fn at(&self, shaft: f64, hub: f64) -> Fit {
        let change = self.shaft.expansion * shaft - self.hub.expansion * hub;
        Fit {
            interference: self.interference + change * self.diameter,
            ..*self
        }
    }
}

#[cfg(test)]
#[path = "fit_tests.rs"]
mod tests;
