// SPDX-License-Identifier: AGPL-3.0-or-later
//! An edge that ends on earlier fillets smaller than the one asked for
//! (docs/design/fillet-corners.md §2a): the vertical edges of a pocket at
//! radius 5 after its floor was rounded at 2.
//!
//! A ball larger than the earlier rounds cannot roll into them; the shape
//! wanted is the one with the larger rounds made first and the smaller one
//! running round them. So that order is made: the earlier rounds are taken
//! out again ([`crate::defeature::remove_faces`], their faces carried on to
//! the sharp edge), the edges are filleted, and the smaller rounds are laid
//! again along the edges they came from and the arcs now between them. Every
//! face is traced back through the three steps, so an earlier round keeps
//! its face.
//!
//! The other way round, a smaller ball meeting larger rounds, takes a corner
//! patch (`onto_larger.rs`).

use super::earlier::{
    bare_edges, before, distance_to, earlier_rounds, edge_through, input_edge, middle,
    nearest_round, nearest_vertex, ON,
};
use super::{fillet_in, propagate, FilletFace, FilletOptions, Filleted};
use crate::brep::{EdgeId, FaceId, Solid};
use crate::defeature::remove_faces;
use crate::tol;

/// `edges` filleted at `radius` where smaller fillets were made first;
/// `None` when that is not what stops them, or the order cannot be turned.
pub(super) fn over_smaller(solid: &Solid, edges: &[EdgeId], radius: f64) -> Option<Filleted> {
    let options = FilletOptions::default();
    let list = propagate(solid, edges);
    let (rounds, small) = earlier_rounds(solid, &list)?;
    if small >= radius - tol::LINEAR {
        return None;
    }
    let healed = remove_faces(solid, &rounds).ok()?;
    let sharp = &healed.solid;
    let picked: Vec<EdgeId> = list
        .iter()
        .map(|&e| edge_through(sharp, middle(solid, e)))
        .collect::<Option<_>>()?;
    let large = fillet_in(sharp, &picked, radius, &options).ok()?;
    // The edges the earlier rounds lay on, as the larger fillets left them.
    let bare = bare_edges(solid, sharp);
    let base: Vec<EdgeId> = (0..large.solid.edges.len())
        .filter(|&e| !large.solid.edges[e].seam)
        .filter(|&e| {
            let m = middle(&large.solid, e);
            bare.iter().any(|&b| distance_to(sharp, b, m) <= ON)
        })
        .collect();
    if base.is_empty() {
        return None;
    }
    let done = fillet_in(&large.solid, &base, small, &options).ok()?;
    let original = |e: EdgeId| input_edge(solid, sharp, &list, e);
    let first_step = |f: FaceId, touched: bool| match &large.faces[f] {
        FilletFace::Input { face, modified } => before(healed.faces[*face], touched || *modified),
        FilletFace::Fillet { edge, merged } => FilletFace::Fillet {
            edge: original(*edge),
            merged: merged.iter().map(|&e| original(e)).collect(),
        },
        FilletFace::Corner { vertex } => FilletFace::Corner {
            vertex: nearest_vertex(solid, sharp.vertices[*vertex]),
        },
        // A fillet of one radius has no limits.
        stop @ FilletFace::Stop { .. } => stop.clone(),
        FilletFace::End { edge, vertex } => FilletFace::End {
            edge: original(*edge),
            vertex: nearest_vertex(solid, sharp.vertices[*vertex]),
        },
    };
    let faces = done
        .faces
        .iter()
        .map(|f| match f {
            FilletFace::Input { face, modified } => Some(first_step(*face, *modified)),
            // The smaller round again: the earlier face it replaces.
            FilletFace::Fillet { edge, .. }
            | FilletFace::End { edge, .. }
            | FilletFace::Stop { edge, .. } => {
                nearest_round(solid, &rounds, middle(&large.solid, *edge)).map(|face| {
                    FilletFace::Input {
                        face,
                        modified: true,
                    }
                })
            }
            FilletFace::Corner { vertex } => {
                nearest_round(solid, &rounds, large.solid.vertices[*vertex]).map(|face| {
                    FilletFace::Input {
                        face,
                        modified: true,
                    }
                })
            }
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Filleted {
        solid: done.solid,
        faces,
        edges: list,
    })
}
