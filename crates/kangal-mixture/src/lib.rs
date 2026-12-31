// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several stuffs as one even material, by formula (docs/design/mixtures.md).
//!
//! - [`Stuff`]: stiffness, growth by warmth, conductivity and density of an
//!   even material with directions.
//! - [`Inclusions`]: fibres of any length, or balls, all one way in a resin
//!   (Mori and Tanaka 1973 with Eshelby's tensor).
//! - [`Lying`]: the same fibres lying many ways, from the table of their
//!   directions.
//! - [`Cloth`]: bundles in warp and weft with their waves.
//! - [`grains`]: a metal of grains that lie every way.
//! - [`fibre_of`]: the fibre found back from tests of the ply.
//! - [`Strewn`]: balls or rods laid by chance into a box that repeats.
//!
//! Units: MPa, 1/K, W/(m K), kg/m³. Axis 1 is along the fibre.

mod chance;
mod cloth;
mod found;
mod grain;
mod inclusion;
mod lying;
mod strewn;
mod stuff;
mod tensor;

pub use cloth::{Cloth, ClothError};
pub use found::{fibre_of, FoundFibre, PLY_VALUES};
pub use grain::{grains, Grains};
pub use inclusion::{by_volume, Inclusions};
pub use lying::Lying;
pub use strewn::{Piece, Strewn, StrewnError};
pub use stuff::{growth_of_two, Constants, Stuff};
pub use tensor::Matrix6;
