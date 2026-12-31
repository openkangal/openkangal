// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a mesh will leave out, before it is made: the first skin is made and
//! drawn together as for the mesh, and no more. So it is not guessed.
//!
//! Design: `docs/design/mesh-joined-faces.md`.

use super::{limits, widths};
use crate::mesher::Mesher;
use crate::stop::triangles_of;
use crate::{MeshError, MeshOptions};
use glam::DVec3;
use kangal_geom::brep::{EdgeId, FaceId, Solid};

/// A face or an edge that the mesh will not have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gone {
    pub what: Detail,
    /// Its width, or its length.
    pub size: f64,
    pub at: DVec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Face(FaceId),
    Edge(EdgeId),
}

/// The details of a part as a mesh will have them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    /// What goes, the smallest first; the edges of a face that goes are not named
    /// again.
    pub gone: Vec<Gone>,
    /// The shortest edge that stays, with its middle.
    pub shortest: Option<(f64, DVec3)>,
}

/// What a mesh of `solid` with `opts` will leave out.
pub fn details(solid: &Solid, opts: &MeshOptions) -> Result<Details, MeshError> {
    if !(opts.size > 0.0 && opts.size.is_finite()) {
        return Err(MeshError::BadInput("size must be positive".into()));
    }
    let mut m = Mesher::new(solid, opts)?;
    m.build_skin()?;
    m.leave_out_small(0.0)?;
    let mut stays = vec![false; solid.edges.len()];
    let pieces = m.segs.iter().filter(|s| s.alive);
    pieces.for_each(|s| stays[s.edge as usize] = true);
    let middle = |e: EdgeId| {
        let edge = &solid.edges[e];
        edge.eval(0.5 * (edge.t0 + edge.t1))
    };
    let mut out = Details::default();
    let mut of_face = vec![false; solid.edges.len()];
    if !m.gone.is_empty() {
        let widths = widths(solid, &triangles_of(solid, opts)?);
        for &f in &m.gone {
            let edges: Vec<EdgeId> = (solid.faces[f].loops.iter().flatten())
                .map(|c| c.edge)
                .collect();
            edges.iter().for_each(|e| of_face[*e] = true);
            let sum: DVec3 = edges.iter().map(|e| middle(*e)).sum();
            out.gone.push(Gone {
                what: Detail::Face(f),
                size: widths[f].0,
                at: sum / edges.len().max(1) as f64,
            });
        }
    }
    for (e, edge) in solid.edges.iter().enumerate() {
        let size = limits::length(edge);
        if stays[e] {
            let shorter = out.shortest.is_none_or(|(l, _)| size < l);
            if shorter && !edge.seam {
                out.shortest = Some((size, middle(e)));
            }
        } else if !of_face[e] && !edge.seam && !solid.edge_faces(e).is_empty() {
            out.gone.push(Gone {
                what: Detail::Edge(e),
                size,
                at: middle(e),
            });
        }
    }
    out.gone.sort_by(|a, b| a.size.total_cmp(&b.size));
    Ok(out)
}
