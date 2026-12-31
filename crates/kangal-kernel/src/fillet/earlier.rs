// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rounds an edge ends on that were made before it
//! (docs/design/fillet-corners.md §2a, §2b): which they are, the edges they
//! lay on once they are taken off again, and where the faces of the body
//! without them come from.

use super::ends::tangent_planes;
use super::FilletFace;
use crate::brep::{EdgeId, FaceId, Solid, VertexId};
use crate::defeature::HealedFace;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;

/// How near a point must lie to an edge to be on it.
pub(super) const ON: f64 = 10.0 * tol::LINEAR;

/// The earlier fillets the edges `list` end on, with every round joined to
/// them of the same radius and convexity, and that radius; `None` when
/// there are none, or they are not all alike.
pub(super) fn earlier_rounds(solid: &Solid, list: &[EdgeId]) -> Option<(Vec<FaceId>, f64)> {
    let mut rounds: Vec<FaceId> = Vec::new();
    for &e in list {
        let edge = &solid.edges[e];
        let own = solid.edge_faces(e);
        for f in [edge.start, edge.end]
            .into_iter()
            .flat_map(|v| solid.vertex_faces(v))
        {
            let Surface::Cylinder(cy) = &solid.faces[f].surface else {
                continue;
            };
            if !own.contains(&f) && !rounds.contains(&f) && tangent_planes(solid, f, cy).len() >= 2
            {
                rounds.push(f);
            }
        }
    }
    let first = *rounds.first()?;
    let (radius, hollow) = round_of(solid, first)?;
    let same = |f: FaceId| {
        round_of(solid, f).is_some_and(|(r, h)| h == hollow && (r - radius).abs() <= tol::LINEAR)
    };
    if !rounds.iter().all(|&f| same(f)) {
        return None;
    }
    let mut next = 0;
    while next < rounds.len() {
        let f = rounds[next];
        next += 1;
        for ce in solid.faces[f].loops.iter().flatten() {
            for g in solid.edge_faces(ce.edge) {
                if !rounds.contains(&g) && same(g) {
                    rounds.push(g);
                }
            }
        }
    }
    Some((rounds, radius))
}

/// The ball radius of a face a constant fillet can have made, and whether
/// the material lies outside it (a concave edge's fillet).
fn round_of(solid: &Solid, f: FaceId) -> Option<(f64, bool)> {
    let face = &solid.faces[f];
    let r = match &face.surface {
        Surface::Cylinder(c) => c.radius,
        Surface::Torus(t) => t.minor,
        Surface::Sphere(s) => s.radius,
        _ => return None,
    };
    Some((r, face.reversed))
}

/// The edges of `sharp` that `solid` has no trace of: those the removed
/// rounds lay on.
pub(super) fn bare_edges(solid: &Solid, sharp: &Solid) -> Vec<EdgeId> {
    (0..sharp.edges.len())
        .filter(|&e| !sharp.edges[e].seam && edge_through(solid, middle(sharp, e)).is_none())
        .collect()
}

pub(super) fn middle(solid: &Solid, e: EdgeId) -> DVec3 {
    let edge = &solid.edges[e];
    edge.eval(0.5 * (edge.t0 + edge.t1))
}

/// The distance from `p` to edge `e` within its ends.
pub(super) fn distance_to(solid: &Solid, e: EdgeId, p: DVec3) -> f64 {
    let edge = &solid.edges[e];
    edge.eval(edge.curve.project_in(p, edge.t0, edge.t1))
        .distance(p)
}

/// The edge of `solid` running through `p`.
pub(super) fn edge_through(solid: &Solid, p: DVec3) -> Option<EdgeId> {
    (0..solid.edges.len()).find(|&e| !solid.edges[e].seam && distance_to(solid, e, p) <= ON)
}

pub(super) fn nearest_vertex(solid: &Solid, p: DVec3) -> VertexId {
    (0..solid.vertices.len())
        .min_by(|&a, &b| {
            let d = |v: VertexId| solid.vertices[v].distance(p);
            d(a).total_cmp(&d(b))
        })
        .unwrap_or(0)
}

/// The one of `rounds` whose surface is nearest to `p`.
pub(super) fn nearest_round(solid: &Solid, rounds: &[FaceId], p: DVec3) -> Option<FaceId> {
    rounds.iter().copied().min_by(|&a, &b| {
        let d = |f: FaceId| solid.faces[f].surface.distance(p);
        d(a).total_cmp(&d(b))
    })
}

/// The edge of `list` that edge `e` of the body without the rounds was.
pub(super) fn input_edge(solid: &Solid, sharp: &Solid, list: &[EdgeId], e: EdgeId) -> EdgeId {
    list.iter()
        .copied()
        .find(|&x| distance_to(sharp, e, middle(solid, x)) <= ON)
        .or_else(|| edge_through(solid, middle(sharp, e)))
        .unwrap_or(list[0])
}

/// A face of the body without the rounds as one of the body with them;
/// `touched` when it was changed again since.
pub(super) fn before(face: HealedFace, touched: bool) -> FilletFace {
    let (face, modified) = match face {
        HealedFace::Input { face, modified } => (face, touched || modified),
        HealedFace::Extended { neighbour } => (neighbour, true),
        HealedFace::Replacing { face } => (face, true),
    };
    FilletFace::Input { face, modified }
}
