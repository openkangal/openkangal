// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outer triangles of a volume mesh, for drawing results on the
//! deformed part (docs/design/analysis-document.md, "Results").

use kangal_field::Mesh;

/// The boundary as triangles of node indices, outwards.
pub(crate) fn skin(mesh: &Mesh) -> Vec<[u32; 3]> {
    let sides = mesh.outer_faces().into_iter();
    let cut = sides.flat_map(|(e, side)| mesh.face_triangles(e as usize, side as usize));
    cut.collect()
}
