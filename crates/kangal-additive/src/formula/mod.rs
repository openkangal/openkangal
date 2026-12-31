// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a beam, a cooling layer, two metals and an oven do, by formula
//! (docs/design/melting-and-sintering.md): no grid, each with a known answer.
//!
//! - [`Pool`]: what melts under a beam or arc that moves over a thick plate.
//! - [`Radiating`]: a layer that only radiates, as in a vacuum.
//! - [`Strip`]: two metals one on the other that cool together.
//! - [`Green`]: a part of powder that gets dense in an oven, shrinks and sags.
//!
//! Units: mm, N, MPa, s, K and W.

mod bed;
mod pool;
mod sinter;
mod strip;

pub use bed::Radiating;
pub use pool::{Edge, Pool, Shape, Tracks as PoolTracks};
pub use sinter::{Densified, Green, Span};
pub use strip::{Bowed, Ply, Strip};

/// Stefan and Boltzmann, W/(mm²·K⁴).
pub const RADIATION: f64 = 5.670_374_419e-14;
