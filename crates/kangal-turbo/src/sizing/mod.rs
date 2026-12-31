// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mean-line sizing of turbomachinery stages (docs/design/bladed-wheel.md):
//! from what a stage has to do to its diameters, widths, blade angles and
//! blade numbers, with estimated losses and checks of the usual limits.
//!
//! SI units throughout (m, kg/s, K, Pa, rad, rad/s). Efficiencies come from
//! public correlations and are estimates: good for a first drawing, not for
//! a guarantee. The formulas are those of the open textbooks named in each
//! module.

pub mod axial_compressor;
pub mod axial_turbine;
pub mod compressor;
pub mod fan;
pub mod gas;
pub mod jet;
pub mod pump;
pub mod radial_turbine;
pub mod shock;
#[cfg(test)]
mod tests;
pub mod vanes;

pub use gas::{Gas, Total};

/// Standard gravity, m/s².
pub const GRAVITY: f64 = 9.80665;

/// A limit a design comes near to or passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Limit {
    /// Speed of the blade tips, m/s.
    TipSpeed,
    /// Relative Mach number at the tip of the inlet.
    InletMach,
    /// Mach number of the flow leaving a wheel or a row of vanes.
    OutletMach,
    /// How much the wheel slows the relative flow down (inlet over outlet).
    Slowing,
    /// Diffusion factor of an axial blade.
    Diffusion,
    /// The annulus or the passage is close to choking.
    Choking,
    /// Work per kilogram over the square of the blade speed.
    Loading,
    /// Reaction at the hub: below zero the blades there slow the flow.
    HubReaction,
    /// Pull of a blade on its root, MPa.
    BladePull,
    /// Exit width over the diameter of the wheel.
    Width,
    /// Eye or outlet diameter over the diameter of the wheel.
    Eye,
    /// Head left above vapour pressure against the head needed, m.
    Cavitation,
    /// Speed number outside the range of this kind of wheel.
    SpeedNumber,
}

/// A limit that is not kept: the value and what it should not pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warning {
    pub limit: Limit,
    pub value: f64,
    pub allowed: f64,
}

/// Collects the limits a design passes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Checks(pub Vec<Warning>);

impl Checks {
    pub fn at_most(&mut self, limit: Limit, value: f64, allowed: f64) {
        if value > allowed {
            self.0.push(Warning {
                limit,
                value,
                allowed,
            });
        }
    }

    pub fn at_least(&mut self, limit: Limit, value: f64, allowed: f64) {
        if value < allowed {
            self.0.push(Warning {
                limit,
                value,
                allowed,
            });
        }
    }
}

/// Why a stage cannot be sized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizingError {
    /// An input is missing, zero or out of its range, by name.
    BadInput(&'static str),
    /// No annulus passes this much flow at subsonic speed.
    Choked,
    /// The stage cannot do this much work with these choices.
    NoWork,
}

/// A velocity triangle: blade speed, axial or meridional velocity, and the
/// swirl of the absolute flow (positive with the rotation).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Triangle {
    pub blade_speed: f64,
    pub through: f64,
    pub swirl: f64,
}

impl Triangle {
    pub fn absolute(&self) -> f64 {
        self.through.hypot(self.swirl)
    }

    pub fn relative(&self) -> f64 {
        self.through.hypot(self.swirl - self.blade_speed)
    }

    /// Angle of the absolute flow from the meridional direction, positive
    /// with the rotation.
    pub fn flow_angle(&self) -> f64 {
        self.swirl.atan2(self.through)
    }

    /// Angle of the relative flow from the meridional direction, positive
    /// against the rotation.
    pub fn relative_angle(&self) -> f64 {
        (self.blade_speed - self.swirl).atan2(self.through)
    }
}

/// Slip factor after Wiesner (1967): the part of the blade speed the swirl
/// reaches behind `blades` blades leaning back by `backsweep`.
pub fn slip_factor(blades: f64, backsweep: f64) -> f64 {
    1.0 - backsweep.cos().sqrt() / blades.powf(0.7)
}

/// The same behind a wide eye: past a limit of the mean radius of the inlet
/// over that of the rim, `eye`, the blades are too short to turn the flow as
/// far (Wiesner; M. R. Galvas, NASA TM X-2594, 1972).
pub fn slip_behind(blades: f64, backsweep: f64, eye: f64) -> f64 {
    let limit = (-8.16 * backsweep.cos() / blades).exp();
    let past = ((eye - limit) / (1.0 - limit)).clamp(0.0, 1.0);
    slip_factor(blades, backsweep) * (1.0 - past.powi(3))
}

/// What the work of the blades counts in the measure of how much they slow
/// the flow: less where splitters share it (M. R. Galvas, NASA TN D-7487,
/// 1973).
pub(crate) fn work_slows(splitters: bool) -> f64 {
    match splitters {
        true => 0.6,
        false => 0.75,
    }
}

/// `value` when it is a usable positive number.
pub(crate) fn positive(value: f64, name: &'static str) -> Result<f64, SizingError> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(SizingError::BadInput(name))
    }
}
