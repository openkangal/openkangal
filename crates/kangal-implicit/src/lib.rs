// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal implicit modelling kernel, the core of the Generative Texture
//! workbench (docs/design/implicit-core.md).
//!
//! - [`Graph`]: a hash-consed DAG of signed distance expressions
//!   (primitives, booleans, smooth booleans, offset, shell, transforms, TPMS
//!   fields, remap, clamp, field nodes (axis, constants, arithmetic,
//!   distance, graded TPMS, beam lattices) and [`DistanceLeaf`]s), each node with a
//!   [`DistanceKind`]. It reads and writes JSON with versioned op names.
//! - [`Tape`]: the expression compiled to SSA instructions, run by the
//!   point, batch, interval and gradient evaluators ([`eval`]); an interval
//!   evaluation shortens the tape for its box.
//! - [`search`]: the octree search for the cells near the surface.
//! - [`mesh`]: the Surface Nets preview mesh, closed and oriented.
//! - [`BrepDistance`]: an OpenKangal B-rep solid as a leaf;
//!   [`FaceDistance`]: the distance from some of its faces.
//! - [`GridLeaf`]: a stored voxel grid as a distance or as a field.
//! - [`lattice`]: the struts of a beam lattice as beams (3MF).
//! - [`texture`]: surface textures (knurls, dimples, ribs, Voronoi cells,
//!   images) and Voronoi walls as field leaves.
//! - [`round`]: a pattern whose cells run round an axis.
//! - [`infill`]: the fills of a 3D printer as field leaves.
//!
//! Everything is deterministic: the same expression and points give the
//! same bits on every platform (own sine and cosine, no fused operations).
//! No platform code: it builds for wasm. Long searches spread over the
//! cores where there are threads ([`par`]), with the same result as on
//! one.

pub mod brep;
pub mod compose;
pub mod dag;
pub mod det;
pub mod error;
pub mod eval;
pub mod grid;
pub mod infill;
pub mod interval;
mod json;
pub mod kind;
pub mod lattice;
pub mod leaf;
pub mod mesh;
pub mod par;
mod reach;
pub mod round;
pub mod search;
pub mod tape;
pub mod texture;
pub mod trace;

#[cfg(test)]
mod tests;

pub use brep::{BrepDistance, FaceDistance};
pub use compose::LeafSwap;
pub use dag::{CellGrading, Graph, LatticeKind, Node, NodeId, Op, TpmsKind, Warning};
pub use error::{BuildError, JsonError, MeshError};
pub use eval::{BatchEval, GradEval, IntervalEval, PointEval};
pub use grid::GridLeaf;
pub use infill::InfillPattern;
pub use interval::Interval;
pub use kind::DistanceKind;
pub use leaf::DistanceLeaf;
pub use mesh::{mesh, Mesh, MeshSpec, MeshStats};
pub use search::{CancelToken, Grid, Limits, SearchStats};
pub use tape::Tape;
pub use trace::{Rigid, Source, Traced, Tracer};
