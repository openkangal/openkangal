// SPDX-License-Identifier: AGPL-3.0-or-later
//! Filling, packing and cooling of moulded thin parts
//! (docs/design/moulding.md).
//!
//! - [`Melt`]: how thick the melt is over shear rate, temperature and
//!   pressure; [`Volume`]: how much room it takes.
//! - [`Cavity`]: the part as tetrahedra, with the thickness of the wall at
//!   each of them found from its two sides.
//! - [`fill`]: the pressure between two cooled walls, the front that moves,
//!   the layer that freezes.
//! - [`meetings`], [`air_ends`]: where fronts meet and where air is caught.
//! - [`pack`]: what is pressed in afterwards, cooling, shrinkage, sinks.
//! - [`gate_places`]: where a gate asks the least pressure.
//! - [`tool`]: cooling holes, ejector pins and runners by closed formulas.
//!
//! Units: mm, N, MPa, s, K and mW.

mod cavity;
mod error;
mod fill;
mod front;
mod gap;
mod gates;
mod melt;
mod pack;
mod pressure;
mod thickness;
pub mod tool;
mod volume;
mod walls;
mod warp;

pub use cavity::{Cavity, Room};
pub use error::MouldError;
pub use fill::{fill, Filling, Moment, Process};
pub use front::{air_ends, meetings, AirEnd, MEET_FROM};
pub use gap::{Gap, LAYERS};
pub use gates::{gate_places, GatePlaces, Ranked};
pub use melt::{Melt, Shear, Thickness};
pub use pack::{cooling_time, pack, Packed, Packing};
pub use volume::Volume;
pub use warp::Warped;
