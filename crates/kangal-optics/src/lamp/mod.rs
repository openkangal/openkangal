// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lamps, light guides and lit parts: many rays by chance from sources
//! through bodies of any shape (docs/design/optics.md).
//!
//! A [`Scene`] holds the bodies as triangles, with the exact faces behind
//! them where there are any ([`Exact`]) and what each face does with light
//! ([`Finish`]). [`run`] sends rays from [`Source`]s and counts where the
//! light ends: on faces ([`Lit::lux`]), out into the open by angle, in the
//! bodies, with the error of each number that chance leaves. The same seed
//! gives the same numbers on every computer. [`look`] says what an eye sees of
//! it, [`file`] reads what makers say of their lamps.

mod colour;
mod eye;
pub mod file;
pub mod glare;
mod grid;
mod measured;
mod milk;
#[cfg(test)]
mod room_tests;
mod run;
mod scene;
mod sheet;
mod sky;
mod source;
mod spectrum;
#[cfg(test)]
mod tests;
mod tree;

pub use colour::{eye, Colouring, LUMENS};
pub use eye::{look, Eye, Seen, View};
pub use grid::Grid;
pub use measured::Measured;
pub use milk::Milk;
pub use run::{run, Counted, Lit, OnSheet, Order, Way, ANGLES};
pub use scene::{Body, Exact, Face, Finish, Scene};
pub use sheet::Sheet;
pub use sky::{sun, Moment, Sky};
pub use source::{Pattern, Shape, Source};
pub use spectrum::{Spectrum, VISIBLE};
pub(crate) use tree::Tree;
