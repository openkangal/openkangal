// SPDX-License-Identifier: AGPL-3.0-or-later
//! An edge that ends on earlier fillets larger than the one asked for
//! (docs/design/fillet-corners.md §2b): the upright edges of a box at radius
//! 2 after its top was rounded at 6.
//!
//! The smaller ball rolls down the crease of the larger rounds, along contacts
//! that end in one point: no tool cuts that. So the earlier rounds are taken
//! off, and all the edges filleted again together, each with its own radius:
//! the balls close the corner, or a patch does where they cannot
//! (docs/design/fillet-setback.md §3a). An earlier round keeps its face.

use super::earlier::{
    bare_edges, before, earlier_rounds, edge_through, input_edge, middle, nearest_round,
    nearest_vertex,
};
use super::shaped::fillet_spec;
use super::{propagate, FilletFace, FilletSpec, Filleted};
use crate::brep::{EdgeId, Solid, VertexId};
use crate::defeature::remove_faces;
use crate::tol;

/// `edges` filleted at `radius` where larger fillets were made first; `None`
/// when that is not what stops them, or the corners do not close.
pub(super) fn onto_larger(solid: &Solid, edges: &[EdgeId], radius: f64) -> Option<Filleted> {
    let list = propagate(solid, edges);
    let (rounds, large) = earlier_rounds(solid, &list)?;
    if large <= radius + tol::LINEAR {
        return None;
    }
    let healed = remove_faces(solid, &rounds).ok()?;
    let sharp = &healed.solid;
    let picked: Vec<EdgeId> = list
        .iter()
        .map(|&e| edge_through(sharp, middle(solid, e)))
        .collect::<Option<_>>()?;
    let bare = bare_edges(solid, sharp);
    let all: Vec<EdgeId> = picked.iter().chain(&bare).copied().collect();
    let spec = FilletSpec {
        own_size: (picked.iter().map(|&e| (e, radius)))
            .chain(bare.iter().map(|&e| (e, large)))
            .collect(),
        ..FilletSpec::new(radius)
    };
    let done = fillet_spec(sharp, &all, &spec).ok()?;
    // A corner of the picked edges is new; any other was part of a round.
    let ends = |v: VertexId| {
        let on = |e: &EdgeId| [sharp.edges[*e].start, sharp.edges[*e].end].contains(&v);
        picked.iter().any(on)
    };
    let round_at = |p| {
        nearest_round(solid, &rounds, p).map(|face| FilletFace::Input {
            face,
            modified: true,
        })
    };
    let origin = |f: &FilletFace| match f {
        FilletFace::Input { face, modified } => Some(before(healed.faces[*face], *modified)),
        FilletFace::Fillet { edge, .. } if !picked.contains(edge) => round_at(middle(sharp, *edge)),
        FilletFace::Fillet { edge, merged } => Some(FilletFace::Fillet {
            edge: input_edge(solid, sharp, &list, *edge),
            merged: (merged.iter())
                .map(|&e| input_edge(solid, sharp, &list, e))
                .collect(),
        }),
        FilletFace::Corner { vertex } if !ends(*vertex) => round_at(sharp.vertices[*vertex]),
        FilletFace::Corner { vertex } => Some(FilletFace::Corner {
            vertex: nearest_vertex(solid, sharp.vertices[*vertex]),
        }),
        // Without limits nothing stops before its end.
        FilletFace::Stop { .. } | FilletFace::End { .. } => None,
    };
    Some(Filleted {
        faces: done.faces.iter().map(origin).collect::<Option<_>>()?,
        solid: done.solid,
        edges: list,
    })
}
