// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a wheel does away from the point it was sized for
//! (docs/design/machine-maps.md): the maps of a radial compressor and of
//! turbines and the curves of pumps and fans by the mean line, from their dimensions alone. They are what a
//! network of machines (`kangal-network`) is computed with.
//!
//! SI units throughout, as in [`crate::sizing`]. A map is made for one state
//! at the inlet; at another one the same map holds for the corrected flow
//! and speed, which is for the reader of the map to do.
//!
//! Estimates: the losses are correlations of tested wheels. The compressor
//! is checked against a tested one (`tests.rs`): pressure ratios within some
//! 8 %, choking flows within 5 %.

pub mod compressor;
mod curve;
mod diffuser;
mod fan;
mod impeller;
mod line;
mod pump;
pub mod turbine;
mod turbine_geometry;
mod turbine_map;

#[cfg(test)]
mod pump_fan_tests;
#[cfg(test)]
mod tests;

pub use compressor::{Compressor, DiffuserShape};
pub use curve::{CurvePoint, Rubs};
pub use fan::AxialFan;
pub use line::{compressor_map, ChokeBy, CompressorLine, SurgeBy};
pub use pump::CentrifugalPump;
pub use turbine::{Expansion, Turbine};
pub use turbine_map::{turbine_map, TurbineLine};

use crate::sizing::{Gas, Total};

/// One point of a line of constant speed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MapPoint {
    /// kg/s.
    pub flow: f64,
    /// Total pressures: behind over before a compressor, before over behind
    /// a turbine.
    pub ratio: f64,
    /// Total to total.
    pub efficiency: f64,
}

/// The most a gas of the state `total` can carry through a square metre,
/// kg/s: at the speed of sound.
pub(crate) fn choked(gas: &Gas, total: Total) -> f64 {
    let g = gas.gamma;
    let power = (g + 1.0) / (2.0 * (g - 1.0));
    total.p * (g / (gas.r() * total.t)).sqrt() * (2.0 / (g + 1.0)).powf(power)
}
