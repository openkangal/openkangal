// SPDX-License-Identifier: AGPL-3.0-or-later
//! The coloured triangles of a preview that stands for its body (a result
//! of an analysis), drawn by the graphics card as the faces of that body:
//! hidden surfaces are right and a movement stays fluent on large meshes.
//! Without a card `overlays.rs` draws them like any shaded overlay.

use super::*;
use kangal_core::command::Shaded;

/// The triangles of `shaded` as faces seen from both sides.
pub(super) fn faces(shaded: &[Shaded], out: &mut Vec<gpu::MeshVertex>) {
    out.reserve(3 * shaded.len());
    // The mesh of an analysis is coarse: it is lit as the part bends.
    let bare: Vec<[DVec3; 3]> = shaded.iter().map(|(corners, _)| *corners).collect();
    let normals = kangal_core::kernel::shading::crease_normals(&bare);
    for ((corners, colours), normals) in shaded.iter().zip(&normals) {
        for ((p, normal), [r, g, b]) in corners.iter().zip(normals).zip(colours) {
            out.push(gpu::MeshVertex {
                position: p.as_vec3().to_array(),
                normal: normal.as_vec3().to_array(),
                color: paint_gpu::rgba(Color32::from_rgb(*r, *g, *b)),
                // As a surface nothing was made from.
                layer: 1.0,
            });
        }
    }
}
