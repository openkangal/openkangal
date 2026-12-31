// SPDX-License-Identifier: AGPL-3.0-or-later
//! Welds, bolts and press fits judged by rules: the forces a computation
//! gives for a joint, turned into stresses, safeties and words, as a designer
//! checks them by hand. Design: `docs/design/fastening.md`.
//!
//! - [`weld`]: the stress in the throat of a seam, its utilisation, spot
//!   welds, and the seam as stresses for `kangal-fatigue`.
//! - [`bolt`]: preload with its scatter, opening, slip, pressure under the
//!   head, strength, fatigue and the engagement of the thread.
//! - [`fit`]: pressure of an interference fit, what it holds, and how warm
//!   the hub must be to go on.
//!
//! No meshes, no documents. Lengths in mm, forces in N, moments in N·mm,
//! stresses in MPa, temperatures in K.

pub mod bolt;
mod error;
pub mod fit;
mod verdict;
pub mod weld;

pub use error::FastenError;
pub use verdict::{worst, Measure, Verdict};
