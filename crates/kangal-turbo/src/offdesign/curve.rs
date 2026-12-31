// SPDX-License-Identifier: AGPL-3.0-or-later
//! What pumps and fans have in common: a point of their curve, and what
//! rubs in them.

/// A point of the curve of a pump or fan at one speed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CurvePoint {
    /// m³/s.
    pub flow: f64,
    /// Total pressure gained over the density, J/kg.
    pub gained: f64,
    /// Between these it lies most likely.
    pub least: f64,
    pub most: f64,
    /// Of the shaft without its bearings.
    pub efficiency: f64,
    /// Too far below the flow the machine is made for: an estimate.
    pub rough: bool,
}

/// What the walls do to the fluid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rubs {
    /// By size and speed. Kinematic viscosity, m²/s, and roughness, m, which
    /// counts in the passages, not on the discs.
    Walls { viscosity: f64, roughness: f64 },
    /// The same friction factor at every size and speed; a disc then has the
    /// drag of that factor.
    Even(f64),
}

impl Rubs {
    /// Friction factor of a passage (after Fanning: a quarter of that of
    /// Darcy), one formula from slow to rough (S. W. Churchill 1977).
    pub(super) fn friction(&self, velocity: f64, hydraulic: f64) -> f64 {
        match *self {
            Rubs::Even(f) => f,
            Rubs::Walls {
                viscosity,
                roughness,
            } => {
                let re = (velocity * hydraulic / viscosity).max(1.0);
                let rough = 0.27 * roughness / hydraulic;
                let a = (2.457 * (1.0 / ((7.0 / re).powf(0.9) + rough)).ln()).powi(16);
                let b = (37_530.0 / re).powi(16);
                2.0 * ((8.0 / re).powi(12) + (a + b).powf(-1.5)).powf(1.0 / 12.0)
            }
        }
    }

    /// Power both sides of a disc in its room take, over the density: the
    /// turbulent formula of Daily and Nece (1960) for smooth discs, a twentieth
    /// of the radius from the wall. Rough ones take more, which is left out:
    /// no formula for them is known to us from a source that can be read.
    pub(super) fn discs(&self, speed: f64, radius: f64) -> f64 {
        const ROOM: f64 = 0.05;
        let drag = match *self {
            Rubs::Even(f) => f,
            Rubs::Walls { viscosity, .. } => {
                let re = (speed * radius * radius / viscosity).max(1.0);
                0.102 * ROOM.powf(0.1) / re.powf(0.2)
            }
        };
        0.5 * drag * speed.powi(3) * radius.powi(5)
    }
}
