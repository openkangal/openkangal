// SPDX-License-Identifier: AGPL-3.0-or-later
//! The response of a structure to loads that change, worked out from its
//! modes: to harmonic loads ([`harmonic`]), in time ([`transient`]), by a
//! response spectrum ([`spectrum`]) and to random vibration ([`random`]). A
//! wheel of equal sectors has its own way ([`round`]), with the forces of the
//! stream on its blades ([`stream`]).
//!
//! It knows no meshes and no nodes. It takes natural frequencies with their
//! damping ([`Modes`]) and what drives them ([`Excitation`]) and gives
//! **weights**. Anything that depends linearly on the displacements
//! (displacements, strains, stresses, at one node or at all of them) is the
//! sum of its **patterns** times these weights. The patterns come in this
//! order ([`Layout`]):
//!
//! 1. one per mode: the value in the mode shape, scaled to a modal mass of 1;
//! 2. one per excitation, its **rest**: the value under the excitation held
//!    at 1, less what the modes give then: `K⁻¹ F - sum(shape f / omega²)`.
//!    It stands for the modes that are not there;
//! 3. one per excitation, **carried**: the value when the whole moves with
//!    the base by 1 (only for the motion of the base seen from outside).
//!
//! An empty pattern counts as zero. So results at nodes are made only for the
//! frequency, time or quantity asked for ([`patterns`]).
//!
//! Units: frequencies in Hz, times in s, angles in radians; everything else
//! in one consistent set of the caller. Design:
//! `docs/design/response-by-modes.md`.

mod brings;
pub mod channel;
mod combine;
mod complex;
mod coverage;
mod curve;
mod damping;
mod error;
mod excitation;
mod grid;
pub mod hand;
mod harmonic;
mod likeness;
mod matrix;
mod modes;

mod oscillator;
pub mod patterns;
mod peaks;
mod proposal;
mod random;
pub mod round;
mod spectrum;
pub mod stream;
mod transient;
mod unlike;

pub use brings::{shares_of_random, shares_of_swing};
pub use combine::{correlation, Combination, Directions};
pub use complex::Complex;
pub use coverage::{Coverage, Verdict};
pub use curve::{Curve, Interpolation};
pub use damping::Damping;
pub use error::ResponseError;
pub use excitation::{Drive, Excitation, Frame, Layout, Quantity};
pub use grid::{FrequencyRange, Spacing};
pub use harmonic::{harmonic, Harmonic};
pub use likeness::{Likeness, Wave};
pub use matrix::Symmetric;
pub use modes::Modes;
pub use patterns::Form;
pub use peaks::{peaks, Peak};
pub use proposal::proposed_range;
pub use random::{random, random_alike, random_linked, Random};
pub use spectrum::{spectrum, DesignSpectrum, Shaken, SpectrumCase, Stiff};
pub use transient::{transient, Start, TimeSpan, Transient};

pub use unlike::{spectrum_unlike, Ground, Unlike};

/// The `stopped` function of a run that nobody stops.
pub fn never() -> bool {
    false
}
