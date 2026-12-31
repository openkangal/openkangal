// SPDX-License-Identifier: AGPL-3.0-or-later
//! Layered materials (docs/design/composites.md).
//!
//! A [`Stack`] says which layers lie on each other, a [`PlyMaterial`] what a
//! layer is made of. Together they make a [`Laminate`]: its stiffness, what
//! loads, temperature and moisture do to every layer, how far each is from
//! failing ([`failure`]), what happens after the first failure
//! ([`progressive`]) and whether the order of layers is a good one
//! ([`rules`]). [`layup`] holds the plies of a part and [`zones`] makes them
//! from areas of different thickness; the shape of a ply is whatever the
//! caller uses for shapes.
//!
//! **Conventions.** Layers count from the tool surface up, `z` is zero at the
//! middle of the thickness. Angles are in degrees, anticlockwise seen from the
//! top. In-plane values stand in the order `11 22 12`, or `xx yy xy` in the
//! axes of the laminate, with engineering shear. Units: mm, N, MPa, K.

pub mod beam;
pub mod cloth;
pub mod error;
pub mod failure;
pub mod from_matdata;
pub mod laminate;
pub mod layup;
pub mod material;
mod matrix;
pub mod order;
pub mod progressive;
pub mod properties;
pub mod response;
pub mod rules;
pub mod search;
pub mod section;
pub mod stack;
pub mod table;
pub mod through;
mod turn;
pub mod typical;
pub mod written;
pub mod zones;

#[cfg(test)]
mod beam_tests;
#[cfg(test)]
mod cloth_tests;
#[cfg(test)]
mod criteria_tests;
#[cfg(test)]
mod failure_tests;
#[cfg(test)]
mod layup_tests;
#[cfg(test)]
mod progressive_tests;
#[cfg(test)]
mod published_tests;
#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod sandwich_tests;
#[cfg(test)]
mod stack_tests;
#[cfg(test)]
mod test_materials;
#[cfg(test)]
mod theory_tests;
#[cfg(test)]
mod zones_tests;

pub use error::CompositeError;
pub use laminate::{Laminate, Place, Placed, Stiffness};
pub use material::{Core, Kind, Lamina, PlyMaterial, StrainLimits, Strength};
pub use matrix::{Matrix3, Matrix6};
pub use properties::{EngineeringConstants, PolarPoint};
pub use response::{LayerState, Loads, Response, Surroundings};
pub use section::SectionLayer;
pub use stack::{Layer, Stack};
pub use through::{InPile, Pile};
pub use written::NamedStack;
