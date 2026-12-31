// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bearings by calculation (docs/design/bearings.md): what each ball or
//! roller carries at a speed, how stiff the bearing is there, how long it
//! lives and how much heat it makes.
//!
//! - [`Rolling`]: a row of balls, rollers or cone rollers under load, preload and the pull
//!   outward of its own rolling elements; its load ratings, life and friction.
//! - [`Support`]: a soft seat around a bearing, with a film of oil that is
//!   squeezed.
//! - [`Bush`]: a plain bearing by its whole oil film, round or with lobes, of
//!   any width; [`Plain`]: a narrow round one by closed formulas.
//!
//! No meshes, no documents. Lengths in mm, forces in N, masses in t, times in
//! s, stresses in MPa, speeds in rad/s, heat in W.

#[cfg(test)]
mod cone_tests;
mod contact;
mod element;
mod error;
mod film;
mod friction;
mod life;
mod oil;
mod plain;
mod ring;
mod rolling;
mod support;
#[cfg(test)]
mod tests;

pub use contact::{Solid, CERAMIC, STEEL};
pub use error::BearingError;
pub use film::{Bush, Inlet, Outline, Warm};
pub use friction::{Friction, Oil};
pub use life::{for_reliability, Life, Modified, RELIABILITIES};
pub use oil::Warming;
pub use plain::{Plain, PlainState};
pub use rolling::{Element, Kind, Rolling, State, Working};
pub use support::{Squeeze, Support};

/// How a bearing answers a small motion of the shaft across its axis: force in
/// `x` and `y` (rows) for a displacement and a speed in `x` and `y` (columns).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Answer {
    /// N/mm.
    pub stiffness: [[f64; 2]; 2],
    /// N·s/mm.
    pub damping: [[f64; 2]; 2],
}

/// 1/min.
fn per_minute(speed: f64) -> f64 {
    speed * 30.0 / std::f64::consts::PI
}
