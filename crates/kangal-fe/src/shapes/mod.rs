// SPDX-License-Identifier: AGPL-3.0-or-later
//! Strength of one element of any shape: brick, wedge, pyramid or tetrahedron.
//! The studies reach them through `element.rs`, which computes tetrahedra and
//! parabolic elements itself. Shape
//! functions and integration points are those of [`kangal_field::solid`].
//! Design: `docs/design/element-shapes.md`.
//!
//! Displacements are three per node in the order of the nodes, matrices full
//! and row by row, strains and stresses in the order of the crate with
//! engineering shear.

mod inner;
mod loads;
mod mean;
mod stiffness;
#[cfg(test)]
mod test_solve;
#[cfg(test)]
mod tests;

pub use crate::element::FaceValue;
pub use loads::face_forces;
pub(crate) use stiffness::add_strain;
pub use stiffness::{mass, node_strains, plain_stiffness, stiffness, strains_at};
