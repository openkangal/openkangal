// SPDX-License-Identifier: AGPL-3.0-or-later
//! Building a part in layers (docs/design/additive.md): how it warps, which
//! stresses stay in it, where it gets too hot, and what holds it up.
//!
//! - [`Grid`]: the part and its supports as cubes that stand along the way
//!   up, a layer of cubes for some layers of the printer.
//! - [`build`]: layer after layer is laid down and wants to shrink; then the
//!   part is cut from the plate ([`Built::release`]).
//! - [`Tracks`]: a strain along and across tracks that turn; [`Warming`]: with
//!   what the heat of the build adds.
//! - [`Built::release_by`]: supports and plate in an order, cut by cut;
//!   [`Oven`]: stresses that go when the part is hot.
//! - [`heat`]: how warm the part still is when the next layer comes.
//! - [`Pace`]: how long it takes and what it weighs.
//! - [`calibrate`]: how much a layer shrinks on one's own printer, from strips
//!   that were cut free and measured.
//! - [`bend_in_rounds`]: the shape to print so that it warps into the wanted one.
//! - [`fit_box`]: that shape as moved points of a box, for true faces.
//! - [`formula`]: a melt pool, a layer that radiates, two metals and an oven
//!   for powder, without a grid.
//! - [`support`]: supports as struts and walls that can be cut off.
//!
//! Units: mm, N, MPa, s, K and W.

mod box_fit;
mod build;
mod calibrate;
mod error;
pub mod formula;
mod grid;
pub mod heat;
mod oven;
mod pace;
mod plastic;
mod read;
mod release;
mod rounds;
pub mod support;
mod tracks;
mod warming;

#[cfg(test)]
mod tests;

pub use box_fit::{fit_box, BoxFit};
pub use build::{build, build_by, Built, Material, Plan, Shrinking, State};
pub use calibrate::{calibrate, Calibrated, Strip, StripError};
pub use error::PrintError;
pub use grid::{usual_cell, Grid};
pub use kangal_topology::elastic::stiffness::von_mises;
pub use oven::Oven;
pub use pace::Pace;
pub use read::Reading;
pub use release::{Blade, Cut, Order, Released, Stays};
pub use rounds::{bend_in_rounds, Bent, Floor, Left, Rounds};
pub use tracks::Tracks;
pub use warming::{ByTracks, Warming};
