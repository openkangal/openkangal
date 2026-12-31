// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cables along each other over metal, by the equations of lines: what one wire brings
//! into another ([`Bundle`]), what a shield lets in ([`Shield`]) and what a wave from
//! outside does ([`met_along`]). [`Ready`] are the pulses of common tests.
//!
//! The wires lose nothing and have no insulation, they are thin against their height and
//! their distance, and all of them stay below a tenth of a wave over the metal. Lengths in
//! mm, times in s. Design: `docs/design/waves-over-time.md`, "Cables".

mod bundle;
mod met;
mod ready;
mod shield;

pub use bundle::{Bundle, Ends, FirstLook, Moment, Strand};
pub use met::met_along;
pub use ready::Ready;
pub use shield::{Shield, ShieldedEnds};

use crate::LIGHT;

/// Above this part of a wave over the metal a wire is more of an antenna than of a line.
const HIGH: f64 = 0.1;

/// Up to this frequency, Hz, the equations of lines hold for wires this high.
pub fn highest_frequency(height: f64) -> f64 {
    HIGH * LIGHT / height
}
