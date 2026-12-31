// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skin of a solid alone, for shell elements: the first stages of the
//! pipeline, without tetrahedra.

use crate::mesher::Mesher;
use crate::{MeshError, MeshOptions};
use glam::DVec3;
use kangal_geom::brep::{FaceId, Solid};

/// Triangles on the faces of a solid; faces share the points of their edges.
#[derive(Clone, Debug, Default)]
pub struct SurfaceMesh {
    pub points: Vec<DVec3>,
    /// Anticlockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// The face of each triangle.
    pub faces: Vec<FaceId>,
    /// The points on each edge of the solid from its start to its end.
    pub edges: Vec<Vec<u32>>,
    /// The curve parameters of these points.
    pub params: Vec<Vec<f64>>,
}

/// Meshes the faces of `solid` with the sizes of `opts`; what `opts` says about
/// the inside does not count.
pub fn surface_mesh(solid: &Solid, opts: &MeshOptions) -> Result<SurfaceMesh, MeshError> {
    mesh(solid, opts, None)
}

/// Meshes only the faces that are `wanted`. The points on the edges are those of
/// all edges.
pub fn surface_mesh_of(
    solid: &Solid,
    opts: &MeshOptions,
    wanted: &dyn Fn(FaceId) -> bool,
) -> Result<SurfaceMesh, MeshError> {
    mesh(solid, opts, Some(wanted))
}

fn mesh(
    solid: &Solid,
    opts: &MeshOptions,
    wanted: Option<&dyn Fn(FaceId) -> bool>,
) -> Result<SurfaceMesh, MeshError> {
    if !(opts.size > 0.0 && opts.size.is_finite()) {
        return Err(MeshError::BadInput("size must be positive".into()));
    }
    let mut m = Mesher::new(solid, opts)?;
    match wanted {
        Some(wanted) => m.build_skin_of(wanted)?,
        None => m.build_skin()?,
    }
    m.refine_skin()?;
    opts.check_stop()?;
    let mut out = SurfaceMesh::default();
    let mut number = vec![u32::MAX; m.dt.pts.len()];
    for s in m.subs.iter().filter(|s| s.alive) {
        let corners = s.v.map(|v| {
            let own = &mut number[v as usize];
            if *own == u32::MAX {
                *own = out.points.len() as u32;
                out.points.push(m.pt(v));
            }
            *own
        });
        out.triangles.push(corners);
        out.faces.push(s.face as FaceId);
    }
    let mut pieces = vec![Vec::new(); solid.edges.len()];
    for s in m.segs.iter().filter(|s| s.alive) {
        let ends = if s.t[0] <= s.t[1] {
            s.v
        } else {
            [s.v[1], s.v[0]]
        };
        pieces[s.edge as usize].push(([s.t[0].min(s.t[1]), s.t[0].max(s.t[1])], ends));
    }
    for mut own in pieces {
        own.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        let start = own.first().map(|(t, _)| t[0]);
        let params = start.into_iter().chain(own.iter().map(|(t, _)| t[1]));
        out.params.push(params.collect());
        let first = own.first().map(|(_, ends)| ends[0]);
        let all = first.into_iter().chain(own.iter().map(|(_, ends)| ends[1]));
        let all: Vec<u32> = all.collect();
        for v in &all {
            let own = &mut number[*v as usize];
            if *own == u32::MAX {
                *own = out.points.len() as u32;
                out.points.push(m.pt(*v));
            }
        }
        out.edges
            .push(all.into_iter().map(|v| number[v as usize]).collect());
    }
    Ok(out)
}
