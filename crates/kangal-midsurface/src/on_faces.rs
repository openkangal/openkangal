// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces of a solid as the shell itself: the points stay on them, and no wall is
//! looked for. For walls whose thickness is known from elsewhere, such as the
//! layers of a laminate on the faces they are laid on.

use crate::{among_leading, cells, quads, Cells, Midsurface, MidsurfaceError};
use kangal_geom::brep::{BodyKind, FaceId, Solid};
use kangal_volmesh::{surface_mesh, surface_mesh_of, MeshError, MeshOptions};

/// Meshes `faces` of `solid`. The top of the shell looks out of the solid; there
/// is no thickness yet and no face across.
pub fn on_faces(
    solid: &Solid,
    faces: &[FaceId],
    mesh: &MeshOptions,
    with: Cells,
) -> Result<Midsurface, MidsurfaceError> {
    if solid.kind() != Some(BodyKind::Solid) {
        return Err(MidsurfaceError::NotSolid);
    }
    let mut leads = vec![false; solid.faces.len()];
    for face in faces {
        let own = leads.get_mut(*face);
        let wrong = || MeshError::BadInput("a face that is not there".into());
        *own.ok_or_else(|| MidsurfaceError::Mesh(wrong()))? = true;
    }
    if faces.is_empty() {
        return Err(MidsurfaceError::NoWalls);
    }
    let (skin, partners) = match with {
        // The grids need the points on all edges first.
        Cells::Quads => {
            let mut skin = surface_mesh(solid, mesh).map_err(MidsurfaceError::Mesh)?;
            let partners = quads(solid, &mut skin, mesh, &leads)?;
            (skin, partners)
        }
        Cells::Triangles => {
            let skin = surface_mesh_of(solid, mesh, &|f| leads[f]);
            let skin = skin.map_err(MidsurfaceError::Mesh)?;
            let none = vec![None; skin.faces.len()];
            (skin, none)
        }
    };
    let partners = among_leading(&skin, &leads, &partners);
    let mut out = Midsurface {
        points: Vec::new(),
        triangles: Vec::new(),
        cells: Vec::new(),
        thickness: Vec::new(),
        drawn: Vec::new(),
        offsets: Vec::new(),
        tops: Vec::new(),
        bottoms: Vec::new(),
        ties: Vec::new(),
        left: Vec::new(),
        volume: 1.0,
    };
    let mut number = vec![u32::MAX; skin.points.len()];
    for (corners, face) in skin.triangles.iter().zip(&skin.faces) {
        if !leads[*face] {
            continue;
        }
        out.triangles.push(corners.map(|p| {
            let own = &mut number[p as usize];
            if *own == u32::MAX {
                *own = out.points.len() as u32;
                out.points.push(skin.points[p as usize]);
            }
            *own
        }));
        out.tops.push(*face);
    }
    out.thickness = vec![0.0; out.triangles.len()];
    out.drawn = out.thickness.clone();
    out.offsets = out.thickness.clone();
    out.bottoms = vec![None; out.triangles.len()];
    out.cells = cells(&out.triangles, &partners);
    Ok(out)
}
