// SPDX-License-Identifier: AGPL-3.0-or-later
//! Batteries (docs/design/batteries.md):
//!
//! 1. A [`Cell`] is an equivalent circuit: an open voltage, resistances over
//!    charge and temperature, and what its heat warms. [`library`] has some
//!    with their sources, [`fit`] makes one from a measured discharge.
//! 2. A [`Pack`] puts cells into rows beside each other and the rows behind
//!    each other, with the resistances between them. [`run`] draws a [`Load`]
//!    from it over time while its [`Cooling`] takes the heat away.
//! 3. [`layers`] works a cell out from the thickness, pores and particles of
//!    its electrodes; [`ageing`] says how much of its capacity is left.
//! 4. [`runaway`] heats cells until they heat themselves, and says whether
//!    that goes from one to the next.
//!
//! Units: V, A, ohm, s, W, J, K (absolute); the capacity of a cell in Ah, its
//! charge from 0 to 1. A current is positive when the cell is discharged.

pub mod ageing;
mod cell;
mod circuit;
mod cooling;
mod curve;
mod error;
pub mod fit;
pub mod gas_cell;
pub mod layers;
pub mod library;
mod load;
pub mod open;
mod pack;
mod row;
mod run;
pub mod runaway;

pub use cell::{Cell, Lag, Unlike};
pub use circuit::State;
pub use cooling::{Cooling, Stream};
pub use curve::{Curve, Map};
pub use error::BatteryError;
pub use load::{Draw, Load};
pub use pack::{Feed, Pack, Wiring};
pub use run::{run, CellSum, End, Moment, Outcome, Start};

/// Seconds in an hour: As in an Ah.
pub const HOUR: f64 = 3600.0;
/// 0 °C, K.
pub const ZERO: f64 = 273.15;
