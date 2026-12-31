// SPDX-License-Identifier: AGPL-3.0-or-later
//! Networks of a fluid and what drives it (docs/design/network.md): pipes,
//! valves, seals, tanks, heat exchangers, pumps, fans, compressors,
//! turbines, burners, shafts, motors, controllers and metal that holds heat,
//! for liquids and gases, settled or over time.
//!
//! SI units throughout: Pa, K, kg/s, m, W, N·m, rad/s. Pressures are total
//! pressures, against vacuum. No document, no user interface, no platform
//! code.

pub mod body;
pub mod check;
pub mod control;
pub mod curve;
pub mod error;
pub mod exchange;
mod friction;
pub mod gas;
pub mod map;
pub mod mixed;
pub mod model;
pub mod mover;
pub mod outcome;
pub mod part;
pub mod real;
pub mod shaft;
mod solve;
pub mod substance;

#[cfg(test)]
mod tests;

pub use body::{Body, Contact, Film, With};
pub use control::{Control, Sense};
pub use curve::Curve;
pub use error::NetworkError;
pub use exchange::{Arrangement, Exchanger, Films};
pub use gas::{vapour_in_air, Gas, Heat};
pub use kangal_burn::Fuel;
pub use kangal_matdata::real::RealFluid;
pub use mixed::{Guest, Share};
pub use model::{Charge, Draw, Link, Network, Node, Source, Store};
pub use mover::{Moved, Mover, Moves, Rod, Rub, Spool};
pub use outcome::{Flow, Machine, Moment, Outcome, Place, Turning};
pub use part::{Part, Turn};
pub use real::Real;
pub use shaft::{Face, Motor, Shaft, Stream, Torque};
pub use solve::{run, How, Run, Start};
pub use substance::{Air, Liquid, Substance, Thinning, Vapour};
