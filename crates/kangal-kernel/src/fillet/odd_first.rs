// SPDX-License-Identifier: AGPL-3.0-or-later
//! A corner where one filleted edge is of the other kind than the two others:
//! the upright hollow edge of an L and the two raised edges of its top
//! (docs/design/fillet-corners.md, "The odd edge first").
//!
//! The ball cannot turn there, but it need not: with the odd edge rounded
//! first, the two others are joined by an arc in the face they share. They are
//! one smooth chain then, and the ball runs round the corner in a ring of
//! radius `r1 + r2`, which never folds. The surface is exact, where a patch
//! would only be smooth.

use super::earlier::{distance_to, edge_through, middle, nearest_vertex, ON};
use super::{fillet_in, propagate, FilletFace, FilletOptions, Filleted};
use crate::brep::{EdgeId, Solid, VertexId};
use crate::leave_out::is_hollow;
use crate::tol;
use std::collections::BTreeMap;

/// `edges` filleted with the radius `size` gives for each, the odd ones first.
/// `None`: no such corner is among them, the odd edges or the others are not of
/// one radius each, or a step cannot be made.
pub(super) fn odd_first(
    solid: &Solid,
    edges: &[EdgeId],
    size: &dyn Fn(EdgeId) -> f64,
) -> Option<Filleted> {
    let options = FilletOptions::default();
    let list = propagate(solid, edges);
    let odd = odd_edges(solid, &list)?;
    let first = propagate(solid, &odd);
    let rest: Vec<EdgeId> = (list.iter().copied())
        .filter(|e| !first.contains(e))
        .collect();
    let one = fillet_in(solid, &first, one_size(&first, size)?, &options).ok()?;
    // What is left of the others.
    let on_rest = |p| rest.iter().find(|&&e| distance_to(solid, e, p) <= ON);
    let left: Vec<EdgeId> = (0..one.solid.edges.len())
        .filter(|&e| !one.solid.edges[e].seam)
        .filter(|&e| on_rest(middle(&one.solid, e)).is_some())
        .collect();
    let all_there = (rest.iter()).all(|&e| {
        let near = |&g: &EdgeId| distance_to(solid, e, middle(&one.solid, g)) <= ON;
        left.iter().any(near)
    });
    if !all_there {
        return None;
    }
    let two = fillet_in(&one.solid, &left, one_size(&rest, size)?, &options).ok()?;
    let at = |v: VertexId| nearest_vertex(solid, one.solid.vertices[v]);
    let faces = (two.faces.iter())
        .map(|f| match f {
            FilletFace::Input { face, modified } => match &one.faces[*face] {
                FilletFace::Input { face, modified: m } => FilletFace::Input {
                    face: *face,
                    modified: *m || *modified,
                },
                made => made.clone(),
            },
            FilletFace::Fillet { edge, merged } => {
                let p = middle(&one.solid, *edge);
                match on_rest(p) {
                    Some(&own) => FilletFace::Fillet {
                        edge: own,
                        merged: (merged.iter())
                            .filter_map(|&e| edge_through(solid, middle(&one.solid, e)))
                            .collect(),
                    },
                    // The ring along the arc between the others.
                    None => FilletFace::Corner {
                        vertex: nearest_vertex(solid, p),
                    },
                }
            }
            FilletFace::Corner { vertex } => FilletFace::Corner {
                vertex: at(*vertex),
            },
            FilletFace::End { edge, vertex } => FilletFace::End {
                edge: edge_through(solid, middle(&one.solid, *edge)).unwrap_or(rest[0]),
                vertex: at(*vertex),
            },
            stop @ FilletFace::Stop { .. } => stop.clone(),
        })
        .collect();
    Some(Filleted {
        solid: two.solid,
        faces,
        edges: list,
    })
}

/// The radius `size` gives for all of `edges`; `None` when they differ.
fn one_size(edges: &[EdgeId], size: &dyn Fn(EdgeId) -> f64) -> Option<f64> {
    let radius = size(*edges.first()?);
    let same = |&e: &EdgeId| (size(e) - radius).abs() <= tol::LINEAR;
    edges.iter().all(same).then_some(radius)
}

/// The edges of `list` that are alone of their kind at a vertex where three of
/// them end. `None` without any, or when one is odd at one end and not at the
/// other.
fn odd_edges(solid: &Solid, list: &[EdgeId]) -> Option<Vec<EdgeId>> {
    let mut at: BTreeMap<VertexId, Vec<EdgeId>> = BTreeMap::new();
    for &e in list {
        let edge = &solid.edges[e];
        if !edge.is_closed() {
            at.entry(edge.start).or_default().push(e);
            at.entry(edge.end).or_default().push(e);
        }
    }
    let (mut odd, mut others) = (Vec::new(), Vec::new());
    for (v, here) in at {
        // More faces than edges: an earlier round is there too.
        if here.len() != 3 || solid.vertex_faces(v).len() != 3 {
            continue;
        }
        let (hollow, raised): (Vec<EdgeId>, Vec<EdgeId>) =
            here.into_iter().partition(|&e| is_hollow(solid, e));
        let (one, two) = match (hollow.len(), raised.len()) {
            (1, 2) => (hollow, raised),
            (2, 1) => (raised, hollow),
            _ => continue,
        };
        odd.extend(one);
        others.extend(two);
    }
    odd.sort_unstable();
    odd.dedup();
    let clear = !odd.is_empty() && !odd.iter().any(|e| others.contains(e));
    clear.then_some(odd)
}
