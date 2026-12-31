// SPDX-License-Identifier: AGPL-3.0-or-later
//! Voxel grids: numbers stored on a regular grid of cubes
//! (docs/design/voxel-grid.md).
//!
//! - [`Frame`]: where the cubes lie; a value belongs to the middle of its
//!   cube.
//! - [`Dense`]: a value for every cube (densities, stresses, masks);
//!   `Dense::<f32>::to_bytes` is its stored form.
//! - [`Sparse`]: signed distances kept only in bricks near the surface, for
//!   grids too fine to hold whole; [`Sparse::to_bytes`] is its stored form.
//! - [`Smooth`]: a value between the middles, linear or by cubic splines,
//!   with its gradient; [`Range`] bounds it over a box.
//! - [`distance`]: the signed distance to a level of any field.
//! - [`scan`]: the signed distance of a triangle mesh, also an open one.
//! - [`triangle_tree`]: the nearest of many triangles, and inside or outside.
//! - [`smoothing`]: takes the noise out of distances, volume and edges kept.
//! - [`parts`]: which cubes hang together.
//! - [`skin`]: the outside of many parts together, small holes shut.
//! - [`blur`]: averages over a neighbourhood.
//! - [`threads`]: work on whole layers side by side, with the same result
//!   for any number of threads.
//!
//! No physics, no documents, no platform code.

pub mod blur;
mod bytes;
mod dense;
pub mod distance;
mod field_bytes;
mod frame;
pub mod parts;
mod range;
pub mod scan;
pub mod skin;
mod smooth;
pub mod smoothing;
mod sparse;
pub mod threads;
pub mod triangle_tree;

#[cfg(test)]
mod tests;

pub use bytes::StoredError;
pub use dense::Dense;
pub use frame::{Frame, FrameError, MAX_CELLS};
pub use range::Range;
pub use smooth::{Samples, Smooth, Smoothness};
pub use sparse::{Sparse, SparseError, BRICK};
