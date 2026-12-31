// SPDX-License-Identifier: AGPL-3.0-or-later
//! Manufacturability (docs/design/manufacturability.md): a solid is measured
//! against a way of making it. Every [`Finding`] has its place, what was
//! measured, the limit it was held against and, where one is known, the
//! [`Change`] that would settle it.
//!
//! - [`shop`]: the limits and rates of a workshop, each with its source.
//! - [`part`]: the solid prepared for measuring; [`round`] its holes,
//!   [`walls`] its walls and gaps.
//! - [`machining`], [`printing`], [`sheet`], [`moulding`], [`tube`]: the
//!   checks.
//! - [`nest`]: flat parts laid on sheets; [`stock`]: bars sawn out of lengths.
//! - [`cost`]: a rough time and price of each.
//!
//! Lengths in mm, angles in radians except in a shop's own table, where they
//! are degrees as people write them.

pub mod cost;
pub mod finding;
pub mod machining;
pub mod moulding;
pub mod nest;
pub mod part;
pub mod printing;
pub mod round;
pub mod sheet;
pub mod shop;
pub mod stock;
pub mod thickness;
pub mod tube;
pub mod walls;

#[cfg(test)]
mod tests;

pub use finding::{Change, Finding, Place, Rule, Weight};
pub use part::Part;
pub use shop::{Limit, Shop, Unit};
