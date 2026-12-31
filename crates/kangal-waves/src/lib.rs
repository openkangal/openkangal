// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electromagnetic waves at one frequency on tetrahedra, and the closed
//! formulas of lines and filters beside them.
//!
//! * [`Waves::resonances`]: the resonances of a closed space, with their
//!   losses.
//! * [`Waves::at`] and [`Waves::sweep`]: what goes through ports: admittances,
//!   scattering parameters, the field, where power is lost.
//! * [`far`]: what an antenna sends out.
//! * [`Waves::met`]: a wave from outside that meets bodies.
//! * [`cell`]: waves on a pattern that repeats without end.
//! * [`tissue`]: what stays in people nearby; [`first`] and [`links`]: first
//!   sizes of antennas and how much of a wave arrives, by formula.
//! * [`touchstone`]: scattering parameters as a text file; [`networks`]: what is
//!   done with such tables.
//! * [`lines::cables`]: what cables bring into each other, through shields and out of a wave.
//! * [`lines`] and [`filters`]: strips, pairs of them, wires and coaxial lines;
//!   filters from their response to the values of their elements, of lines and of
//!   coupled resonators.
//!
//! Nothing here knows solids, documents or a window.
//!
//! **Units**: mm, s, V, A. A wave number is in 1/mm, a resistivity in ohm mm,
//! a field in V/mm, a power in W. All that swings goes with `exp(jωt)`.
//!
//! Design: `docs/design/waves.md`.

pub mod cell;
mod error;
mod faces;
pub mod far;
mod field;
pub mod filters;
pub mod first;
mod incoming;
mod layer;
pub mod lines;
pub mod links;
mod losses;
mod matrices;
mod mistakes;
mod model;
pub mod networks;
mod pattern;
mod port;
mod resonance;
mod scatter;
mod spread;
mod surfaces;
mod sweep;
pub mod tissue;
pub mod touchstone;
mod vector;
mod waves;

pub use error::WaveError;
pub use faces::{Conducts, Roughness, Sheet};
pub use field::{CornerFields, NodeFields};
pub use incoming::{Incoming, Met};
pub use losses::{Losses, WallLoss};
pub use model::{
    Coat, Fill, Medium, Metal, Open, Port, PortKind, Wall, WallKind, WaveMesh, WaveModel,
    WaveOptions,
};
pub use port::PortMode;
pub use resonance::Resonance;
pub use scatter::{decibel, in_pairs, Matrix, Scattering, SILENT};
pub use spread::{water, Spread};
pub use sweep::{Sweep, SweepPoint};
pub use vector::{C3, J};
pub use waves::{Answer, Waves};

pub use faer::c64;

/// The speed of light, mm/s.
pub const LIGHT: f64 = 2.997_924_58e11;

/// The wave impedance of empty space, ohm (CODATA 2018).
pub const Z0: f64 = 376.730_313_668;

/// The wave number in empty space of a frequency in Hz.
pub fn wave_number(frequency: f64) -> f64 {
    std::f64::consts::TAU * frequency / LIGHT
}

/// The frequency, Hz, of a wave number in empty space.
pub fn frequency(wave_number: f64) -> f64 {
    wave_number * LIGHT / std::f64::consts::TAU
}
