// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cracks: how hard their front is pulled, whether the part breaks, and how
//! long they need to grow until it does (docs/design/cracks.md).
//!
//! Without a mesh:
//!
//! 1. A [`Case`] is a [`Crack`] of a [`Shape`] in a [`Wall`], the [`Stress`]
//!    that would act on its plane if it were not there, and the [`Limit`] of
//!    the material. [`Case::answer`] gives K1 along the front, the place in
//!    the failure assessment diagram, the safety and the critical size.
//! 2. [`Stressed`] finds the place, the wall and the stress for it in a part
//!    that was computed without the crack.
//! 3. [`growth::grow`] follows it under repeated load to the end.
//! 4. [`start::starts`] says whether a crack starts where there is none.
//!
//! In a mesh:
//!
//! 1. [`put_in`] puts the crack inside a [`Contour`] into the mesh of a part.
//! 2. [`front::measure`] reads J and K1, K2 and K3 along its front from the
//!    solution.
//! 3. [`growth::follow`] lets it grow by its own shape, also out of its plane;
//!    [`growth::Tearing`] says at which load a tough metal goes at once.
//!
//! Units: mm, N, MPa and `MPa·√mm`; [`growth::Law::paris`] takes the metres
//! of the usual tables.

mod case;
mod collapse;
mod crack;
mod diagram;
mod doubt;
mod error;
pub mod front;
pub mod growth;
pub mod hand;
mod meshed;
mod place;
pub mod start;
mod stress;

pub use case::{Answer, Case, Critical};
pub use collapse::reference_stress;
pub use crack::{Crack, Shape, Wall};
pub use diagram::{Judged, Limit, Strength, SAFEST};
pub use doubt::Doubt;
pub use error::CrackError;
pub use meshed::{put_in, Asked, Contour, Cracked, Flat, FrontPiece, Near, Turned};
pub use place::{Place, Spot, Stressed};
pub use stress::{Split, Stress};
