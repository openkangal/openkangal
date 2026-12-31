// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is made and measured from a mesh of the part, such as a scan
//! (docs/design/mesh-fit.md): datums through shapes fitted to it, its place in
//! the part, its section, how far it lies from a body, and free-form shapes that
//! follow it.

pub mod align;
pub mod best_fit;
pub mod cloud;
mod coarser;
pub mod datums;
pub mod deviation;
pub mod free;
pub mod section;

pub use crate::implicit::MeshInput;
pub use coarser::coarser;
pub use kangal_mesh::fit;

use fit::Skin;
use glam::DVec3;

/// `mesh` made ready for fitting.
pub fn skin(mesh: &MeshInput) -> Option<Skin> {
    let (points, triangles) = mesh.parts();
    Skin::new(points, triangles)
}

/// The triangle of `skin` nearest to `p`.
pub fn triangle_at(skin: &Skin, p: DVec3) -> Option<u32> {
    let away = |t: u32| {
        let near = kangal_voxel::triangle_tree::nearest(&skin.corners(t), p);
        near.distance_squared(p)
    };
    (0..skin.triangles() as u32)
        .map(|t| (away(t), t))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|best| best.1)
}
