// SPDX-License-Identifier: AGPL-3.0-or-later
//! Material laws from measured curves (docs/design/material-tests.md).
//!
//! A [`Test`] is a curve as a testing machine gives it, read into engineering
//! strain and stress ([`reading`]). [`metal`], [`rubber`], [`relaxation`],
//! [`creep`] and [`cycles`] fit a law to it; [`shifted`] makes one relaxation of
//! several temperatures, [`score`] says which of several laws to take. Every fit is a [`Fit`]: the law's own curve
//! beside the points, how far it is off, the range that was measured, and
//! what has to be said of it. No documents, no window.
//!
//! Units: MPa, seconds for relaxation, hours for creep, kelvin.

pub mod creep;
pub mod cycles;
pub mod fit;
pub mod least;
pub mod metal;
pub mod reading;
pub mod relaxation;
pub mod rubber;
pub mod score;
pub mod search;
pub mod shifted;
mod stable;

#[cfg(test)]
mod creep_tests;
#[cfg(test)]
mod metal_tests;
#[cfg(test)]
mod relaxation_tests;
#[cfg(test)]
mod rubber_tests;

pub use fit::{CalibrationError, Curve, Fit};
pub use reading::{Mode, Reading, StrainAs, StressAs, Test};
