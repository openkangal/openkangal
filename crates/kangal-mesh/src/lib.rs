// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal mesh bodies, the meshing half of the Generative Texture
//! workbench (docs/design/implicit-core.md §11).
//!
//! - [`MeshBody`]: indexed triangles, with its [`Topology`] (watertight,
//!   manifold, what is wrong where it is not).
//! - [`contour`]: an implicit expression to a mesh, Surface Nets for the
//!   preview and dual contouring with sharp features for export.
//! - [`make_manifold`]: parts what only touches, so a watertight dual mesh
//!   becomes a 2-manifold without moving a vertex.
//! - [`finish`]: no slivers and no two vertices at one `f32` point, so
//!   the mesh stays what it is when written ([`MeshBody::written`]).
//! - [`fix_folds`]: no two triangles folded back onto each other at an
//!   edge (where the grid cannot resolve a sharp concave feature).
//! - [`refine`]: no triangle's centre farther from the surface than asked
//!   where splitting an edge can help.
//! - [`levels`]: fewer triangles, for what is far away.
//! - [`boolean`]: mesh booleans (manifold-rust).
//! - [`best_fit`]: the motion that lays a mesh on what it is a scan of.
//! - [`fit`]: planes, cylinders, spheres and cones through a region of a mesh.
//! - [`section`]: where a plane cuts a mesh, as lines and arcs.
//! - [`convert`]: the whole path from an expression to a checked mesh, as
//!   the part features use it.
//!
//! No platform code and no threads: it builds for wasm.

pub mod best_fit;
pub mod body;
pub mod boolean;
pub mod clean;
pub mod coarse;
pub mod contour;
pub mod convert;
pub mod fit;
pub mod fold;
mod keys;
pub mod levels;
#[doc(hidden)]
pub mod qef;
pub mod refine;
pub mod repair;
pub mod section;
mod told;

#[cfg(test)]
mod crease_tests;
#[cfg(test)]
mod fold_tests;
#[cfg(test)]
mod tests;

pub use body::{Fold, MeshBody, Topology, FOLD_COS};
pub use boolean::{boolean, MeshBooleanError, MeshOp};
pub use clean::{finish, separation, Cleanup};
pub use contour::{contour, ContourSpec, ContourStats, Placement};
pub use convert::{convert, Converted, Quality};
pub use fold::{fix_folds, FoldFix};
pub use refine::{refine, Refined};
pub use repair::{make_manifold, weld, Repair};
