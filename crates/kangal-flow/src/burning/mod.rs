// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gas that burns while it flows (docs/design/burning.md): the fuel, what is left of
//! it, carbon monoxide and heat are carried along; density and temperature follow.
//!
//! Heat is counted with that of formation, so burning makes none: it only turns one
//! gas into another of less. All gases and heat spread alike.

mod blend;
mod case;
mod field;
mod glow;
mod heat;
mod result;
mod speed;
mod walls;

pub use case::Burning;
pub(crate) use field::{BurningField, Moves};
pub use result::{Burnt, BurntOpening};
use walls::Behind;

#[cfg(test)]
#[path = "../burning_tests.rs"]
mod tests;
