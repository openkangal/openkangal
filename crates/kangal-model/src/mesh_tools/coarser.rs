// SPDX-License-Identifier: AGPL-3.0-or-later
//! The triangles of a file with fewer of them, to draw it from far away
//! (docs/design/large-products.md, "Pictures").

use glam::DVec3;
use kangal_kernel::geom::Mesh;
use kangal_mesh::{levels, MeshBody};
use std::collections::HashMap;

/// `mesh` nowhere further off than `sag`, and how far it is; `None`: not half
/// of the triangles would be saved.
pub fn coarser(mesh: &Mesh, sag: f64) -> Option<(Mesh, f64)> {
    let mut places: HashMap<[u64; 3], u32> = HashMap::with_capacity(mesh.tris.len() / 2);
    let mut body = MeshBody::default();
    for t in &mesh.tris {
        body.triangles.push(t.p.map(|p| {
            // 0 and -0 are one place.
            let key = (p + DVec3::ZERO).to_array().map(f64::to_bits);
            *places.entry(key).or_insert_with(|| {
                body.positions.push(p);
                body.positions.len() as u32 - 1
            })
        }));
    }
    let labels: Vec<u32> = mesh.tris.iter().map(|t| t.face).collect();
    let (made, faces, far) = levels::coarser(&body, &labels, sag)?;
    let mut out = Mesh {
        edges: mesh.edges.clone(),
        edge_of: mesh.edge_of.clone(),
        ..Mesh::default()
    };
    for (t, face) in made.triangles.iter().zip(faces) {
        let [a, b, c] = made.corners(t)?;
        out.push_tri(a, b, c, face);
    }
    Some((out, far))
}
