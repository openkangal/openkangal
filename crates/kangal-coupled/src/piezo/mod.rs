// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ceramics that strain under a voltage and give one under a load: steady, their
//! natural frequencies, and what they take in over the frequency. The laws are the
//! straight ones; in a strong field the true motion is larger and makes a loop.

mod material;
mod model;
mod motions;
mod steady;
mod swing;

pub use material::{Ceramic, Constants};
pub use model::{Drive, Electrode, Made, PiezoBody, PiezoModel};
pub use motions::{motions, Motion, Motions};
pub use steady::{steady, PiezoState};
pub use swing::{swing, AtFrequency, Swing};
