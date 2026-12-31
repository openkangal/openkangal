// SPDX-License-Identifier: AGPL-3.0-or-later
//! Circuit boards with their parts (docs/design/boards.md):
//!
//! 1. A [`Board`] is an [`Outline`] on a [`Grid`], its [`Layer`]s with their
//!    share of copper, its [`Vias`] and the [`Part`]s on it.
//! 2. [`cool`] finds the temperatures of the board, and of the junction and
//!    the case of every part.
//! 3. [`solder`] says how many cycles of temperature a solder joint lives.
//! 4. [`plate`] finds how the board swings, [`shaking`] how long the leads and
//!    the solder of its parts bear that, [`shock`] whether they bear a blow, and
//!    [`pressed`] how forces at rest bend it.
//! 5. [`pulse`] finds the temperatures of parts that are switched on and off.
//! 6. [`course`] counts the cycles of a course of temperatures, [`hole`] says
//!    how many a plated hole lives, and [`events`] puts all events of a year
//!    together.
//!
//! Units: mm, W, K (absolute), kg, N, MPa. Places are in the plane of the
//! board, from its corner; `top` is the side its third axis points to.

mod air;
mod board;
mod cooling;
pub mod course;
mod error;
pub mod events;
pub mod hole;
pub mod plate;
pub mod pressed;
mod pulses;
pub mod shaking;
pub mod shock;
pub mod solder;
mod stack;

pub use air::{Air, AtPlace, Surroundings};
pub use board::{Board, CopperArea, Grid, Outline, Part, Rect, Side, Top, Vias};
pub use cooling::{cool, Cooled, PartHeat};
pub use error::BoardError;
pub use pulses::{pulse, Pulse, Pulsed};
pub use stack::{Copper, Layer, Sheet, COPPER};
