// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two bodies meshed at once, with the same elements on the faces they share
//! (docs/design/mesh-shared.md, "Same mesh on both sides").

use crate::compute::{check_mesh, options, start};
use crate::{AnalysisError, MeshSpec, Meshed, Stage, Watch};
use kangal_geom::brep::{FaceId, Solid};
use kangal_volmesh::MeshError;

pub use kangal_volmesh::pair::same_faces;

/// Meshes both `solids` with their own settings; `faces`: those that lie on each other, as
/// [`same_faces`] gives them.
pub fn mesh_pair(
    solids: [&Solid; 2],
    specs: [&MeshSpec; 2],
    faces: &[[FaceId; 2]],
    watch: &mut Watch,
) -> Result<[Meshed; 2], AnalysisError> {
    for (solid, spec) in solids.into_iter().zip(specs) {
        check_mesh(solid, spec)?;
    }
    start(watch, Stage::Mesh)?;
    let own = specs.map(|spec| options(spec, watch.stopped));
    match kangal_volmesh::pair::mesh_pair(solids, [&own[0], &own[1]], faces) {
        Ok(both) => Ok(both.map(Meshed::new)),
        Err(MeshError::Stopped) => Err(AnalysisError::Stopped),
        Err(e) => Err(AnalysisError::Mesh(e)),
    }
}
