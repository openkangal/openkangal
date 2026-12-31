// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several fields in one element, solved together on tetrahedra with straight edges
//! whose displacements bend inside: voltage and strain of piezo ceramics
//! ([`piezo`]), water in the pores of the ground that settles ([`settling`]), and
//! bodies strained from within, as iron in a magnetic field ([`strained`]).
//!
//! Units: mm, N, MPa, t, s, V. The unit of charge that keeps the equations of
//! piezo ceramics symmetric is then N·mm/V, a thousandth of a C. Strains and
//! stresses are in the order xx, yy, zz, yz, xz, xy, shear strains as angles.
//! Design: `docs/design/coupled-fields.md`.

mod error;
mod held;
mod mesh;
pub mod moisture;
pub mod piezo;
pub mod settling;
pub mod strained;
mod system;
mod tensor;
mod turned;

pub use error::CoupledError;
pub use held::{Hold, Load, Stand};
#[doc(hidden)]
pub use mesh::block;
pub use mesh::{Mesh, Side};
pub use tensor::{isotropic, von_mises, Six, Tensor};

/// Asked often; `true` ends the computation.
pub type Stopped<'a> = &'a (dyn Fn() -> bool + 'a);
