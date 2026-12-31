// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads and supports of any linear study on solid meshes, as
//! consistent nodal vectors, node directions and stiffness terms. Design:
//! `docs/design/fe-conditions.md`.
//!
//! Units: mm, N, MPa, s, K and kg. Densities are in kg/mm³ and
//! accelerations in mm/s²; [`NEWTON`] turns their product into N/mm³.
//! Faces are `(element, local face)` as in
//! [`kangal_field::Mesh::side_sets`].

mod axes;
mod bearing;
mod body;
mod error;
pub(crate) mod fitted;
mod isostatic;
mod line;
mod load_vector;
mod motion;
mod point;
mod pressing;
pub(crate) mod quadrature;
mod reduction;
mod solve;
mod spread;
mod springs;
mod supports;
mod surface;
pub(crate) mod thermal;
pub(crate) mod vector;

#[cfg(test)]
mod load_tests;
#[cfg(test)]
mod pressing_tests;
#[cfg(test)]
mod solve_tests;
#[cfg(test)]
mod support_tests;
#[cfg(test)]
pub(crate) mod test_parts;

pub use axes::{Axis, AxisSystem};
pub use bearing::{bearing, Bearing};
pub use body::{acceleration, body_force, gravity, rotation};
pub use error::ConditionError;
pub use isostatic::{isostatic, Isostatic};
pub use line::{edge_segments, force_on_edge, line_load, EdgeSegment};
pub use load_vector::{LoadVector, Resultant};
pub use motion::free_motions;
pub use point::{force_at_node, force_at_point};
pub use pressing::Rests;
pub(crate) use pressing::{settle, Unsettled};
pub use reduction::Reduction;
pub use solve::{
    assemble_stiffness, solve_conditions, solve_conditions_with, solve_system, Balance, Bounds,
    StaticSolution,
};
pub use spread::force_and_moment;
pub use springs::Springs;
pub use supports::Supports;
pub use surface::{face_points, hydrostatic, linear_pressure, pressure, traction, SurfacePoint};
pub use thermal::{element_stresses, thermal_load, ElementStresses, Temperatures, ThermalMaterial};

use crate::elements::Elements;
use kangal_field::{ElementBlock, ElementType, Mesh};

/// N per kg·mm/s².
pub const NEWTON: f64 = 1e-3;

/// A face of an element, as in a side set.
pub type Side = (u32, u8);

/// Everything that acts on the part in one load case.
#[derive(Clone, Debug)]
pub struct Conditions {
    /// The sum of the loads.
    pub load: LoadVector,
    pub supports: Supports,
    pub springs: Springs,
    /// Foundations that let go where the part moves away.
    pub rests: Rests,
}

impl Conditions {
    /// No load, no support.
    pub fn new(mesh: &Mesh) -> Self {
        Conditions {
            load: LoadVector::zero(mesh),
            supports: Supports::default(),
            springs: Springs::default(),
            rests: Rests::default(),
        }
    }
}

/// A value of the material: one for the whole mesh, or one per element
/// (several bodies).
#[derive(Clone, Copy, Debug)]
pub enum PerElement<'a, T> {
    One(T),
    Each(&'a [T]),
}

impl<T: Copy> PerElement<'_, T> {
    /// The value of element `e`; [`PerElement::check`] first.
    pub(crate) fn at(&self, e: usize) -> T {
        match self {
            PerElement::One(v) => *v,
            PerElement::Each(v) => v[e],
        }
    }

    /// Refuses a list that does not have one value per element.
    pub(crate) fn check(&self, elements: usize) -> Result<(), ConditionError> {
        match self {
            PerElement::Each(v) if v.len() != elements => Err(ConditionError::WrongLength {
                expected: elements,
                got: v.len(),
            }),
            _ => Ok(()),
        }
    }
}

/// The elements of a mesh of any shapes.
pub(crate) fn solids(mesh: &Mesh) -> Result<Elements<'_>, ConditionError> {
    Ok(crate::elements::solids(mesh)?)
}

/// The one block of tetrahedra, for what knows no other shape.
pub(crate) fn tets(mesh: &Mesh) -> Result<&ElementBlock, ConditionError> {
    match mesh.blocks.as_slice() {
        [b] if matches!(b.ty, ElementType::Tet4 | ElementType::Tet10) => Ok(b),
        _ => Err(crate::FeError::Unsupported.into()),
    }
}

/// The position of `node`.
pub(crate) fn position(mesh: &Mesh, node: u32) -> Result<[f64; 3], ConditionError> {
    mesh.nodes
        .get(node as usize)
        .copied()
        .ok_or_else(|| crate::FeError::BadReference.into())
}
