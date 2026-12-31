// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies on surfaces (docs/design/composites.md, "Draping" and "On surfaces").
//!
//! A [`Skin`] is the surface that is laid on: the faces of a sheet, read as
//! one. An [`Area`] on it is the shape of a ply or a zone. [`Net::drape`] lays
//! a cloth on it from a seed point: shear angles, real fibre directions and
//! the flat pattern ([`flat`]); [`divide`] cuts it into pieces that are laid one
//! by one ([`cloth`]). [`zones`] gives the plies between zones their
//! edges one after another, spread over a [`strip`] where there is one, [`without`] what a zone leaves of another, [`cells`] the zones of a net, [`rule`] an area by a rule in place of a contour, [`sample`] the layers met at a point and
//! [`section`] a cut through them, [`top`] a smooth face over them and [`solid`] the body of all of them. [`lap`] adds what is cut beyond a ply. [`out_of`]
//! finds the plies a wanted solid is made of.
//!
//! The left of a contour, seen from the top, is inside. No documents here.

pub mod area;
pub mod bend;
pub mod border;
pub mod cells;
pub mod cloth;
pub mod curves;
pub mod divide;
pub mod draft;
pub mod error;
mod fence;
pub mod field;
pub mod flat;
pub mod hand;
pub mod lap;
mod layered;
pub mod left;
pub mod map;
mod mirrored;
pub mod moved;
pub mod net;
pub mod out_of;
pub mod region;
mod rolls;
pub mod rosette;
pub mod rule;
pub mod sample;
pub mod seams;
pub mod section;
pub mod skin;
mod slant;
pub mod solid;
pub mod strip;
pub mod top;
pub mod without;
pub mod zones;

#[cfg(test)]
mod area_tests;
#[cfg(test)]
mod flat_tests;
#[cfg(test)]
mod layered_tests;
#[cfg(test)]
mod net_tests;
#[cfg(test)]
mod rule_tests;
#[cfg(test)]
mod slant_tests;
#[cfg(test)]
mod solid_tests;
#[cfg(test)]
mod test_blade;
#[cfg(test)]
mod test_skins;
#[cfg(test)]
mod zones_tests;

pub use area::{Area, Loop, Side};
pub use cloth::{Cloth, ClothPiece};
pub use draft::Draft;
pub use error::LayupError;
pub use lap::Allowance;
pub use net::{Cell, Drape, Net};
pub use rosette::{Rosette, Turns};
pub use rule::{Rule, RuleError};
pub use skin::{Skin, Spot};
