// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ice that a stream of cold drops leaves on a surface (docs/design/flow-ice.md):
//!
//! 1. [`tubes`] send a net of drops towards a body and tell what strikes where, without losing any.
//! 2. [`Spot::settle`] balances heat and water at one place of the wall, [`run`] over many of them,
//!    from which the water runs on to the next.
//! 3. [`Cold`] is the first layer on a body that is kept cold, [`thick`] turns what lies on each
//!    square metre into a thickness on a wall that bends.
//!
//! SI units; temperatures in °C.

mod air;
mod balance;
mod cold;
mod nose;
mod runs;
mod thick;
mod tubes;

pub use air::{over_ice, over_water, Air, COLDEST, WARMEST};
pub use balance::{Found, Spot, HEAT_OF_AIR, MELTS, STEAMS, WATER};
pub use cold::Cold;
pub use nose::Nose;
pub use runs::{run, Place, Ran, Rule};
pub use thick::thick;
pub use tubes::{tubes, Drop, Mark, Net, Patch, Tubes};

/// kg/m³: of drops, of clear ice and of white ice, which holds air.
pub const DROP: f64 = 1000.0;
pub const CLEAR: f64 = 917.0;
pub const WHITE: f64 = 880.0;

#[cfg(test)]
mod tests;
