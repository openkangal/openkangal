// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mesh for drawing in one of the places its body stands in
//! (docs/design/view-display.md §7, "Smooth by itself").

use super::Finer;
use kangal_core::kernel::geom::Mesh;
use kangal_core::kernel::transform::Transform;
use kangal_core::DVec3;
use std::sync::Arc;

/// A finer mesh in the place a shape stands in.
pub(in crate::viewport) enum Placement {
    /// Nothing moved it: the mesh itself.
    Same(Arc<Finer>),
    Moved(Mesh, Arc<Vec<[DVec3; 3]>>),
}

impl Placement {
    pub fn new(finer: &Arc<Finer>, at: Option<&Transform>) -> Placement {
        match at.filter(|t| **t != Transform::identity()) {
            None => Placement::Same(finer.clone()),
            Some(t) => Placement::put(&finer.mesh, &finer.normals, t),
        }
    }

    /// `mesh` with its normals, moved by `t`.
    pub fn put(mesh: &Mesh, normals: &[[DVec3; 3]], t: &Transform) -> Placement {
        let normals = normals.iter().map(|n| n.map(|n| t.direction(n)));
        Placement::Moved(mesh.moved(t), Arc::new(normals.collect()))
    }

    pub fn mesh(&self) -> &Mesh {
        match self {
            Placement::Same(f) => &f.mesh,
            Placement::Moved(mesh, _) => mesh,
        }
    }

    pub fn normals(&self) -> &Arc<Vec<[DVec3; 3]>> {
        match self {
            Placement::Same(f) => &f.normals,
            Placement::Moved(_, normals) => normals,
        }
    }
}
