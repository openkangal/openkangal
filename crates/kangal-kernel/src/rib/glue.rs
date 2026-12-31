// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gluing the pieces of a sweep: the end cap of a piece and the start cap
//! of the next lie on each other (the same section, opposite normals). Both
//! are dropped; the next piece's section vertices and edges are replaced
//! by the first piece's, matched by position. The faces left make one
//! closed shell per region.

use super::{SweepError, SweepTag};
use crate::brep::{CoEdge, EdgeId, FaceId, Lump, Shell, Solid, VertexId};
use crate::prism::FaceTag;
use crate::profile::Region;
use crate::tol;
use std::collections::HashMap;

/// How close matched vertices and edge midpoints must be (mm).
const MATCH: f64 = 1e2 * tol::LINEAR;

/// A piece of a sweep: its faces tagged with `StartCap` at the start of its
/// segment and `EndCap` at the end.
pub(super) struct Piece {
    pub solid: Solid,
    pub tags: Vec<FaceTag>,
    pub segment: usize,
}

/// The vertices of a face's loops.
fn loop_vertices(s: &Solid, f: FaceId) -> Vec<VertexId> {
    let mut out: Vec<VertexId> = s.faces[f]
        .loops
        .iter()
        .flatten()
        .flat_map(|ce| {
            let e = &s.edges[ce.edge];
            [e.start, e.end]
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The edges of a face's loops.
fn loop_edges(s: &Solid, f: FaceId) -> Vec<EdgeId> {
    s.faces[f]
        .loops
        .iter()
        .flatten()
        .map(|ce| ce.edge)
        .collect()
}

/// The middle of an edge.
fn mid(s: &Solid, e: EdgeId) -> glam::DVec3 {
    let e = &s.edges[e];
    e.eval((e.t0 + e.t1) / 2.0)
}

/// The pieces glued in order (the last to the first when `closed`), with
/// the tag of every face of the result.
pub(super) fn glue(pieces: Vec<Piece>, closed: bool) -> Result<(Solid, Vec<SweepTag>), SweepError> {
    let refs: Vec<&Solid> = pieces.iter().map(|p| &p.solid).collect();
    let mut s = Solid::side_by_side(&refs);
    let mut first_face = Vec::with_capacity(pieces.len());
    let mut tags = Vec::new();
    let mut piece_of = Vec::new();
    for (k, p) in pieces.iter().enumerate() {
        first_face.push(tags.len());
        for t in &p.tags {
            tags.push(t.clone());
            piece_of.push(k);
        }
    }
    let n = pieces.len();
    let joints = if closed { n } else { n - 1 };
    let mut removed = vec![false; s.faces.len()];
    let mut vmap: HashMap<VertexId, VertexId> = HashMap::new();
    let mut emap: HashMap<EdgeId, (EdgeId, bool)> = HashMap::new();
    let failed = || SweepError::Unsupported("the pieces of the sweep do not meet");
    for j in 0..joints {
        let (a, b) = (j, (j + 1) % n);
        let caps = |k: usize, end: bool| -> Vec<(FaceId, Vec<usize>)> {
            (0..pieces[k].tags.len())
                .filter_map(|i| match (&pieces[k].tags[i], end) {
                    (FaceTag::EndCap { outer }, true) | (FaceTag::StartCap { outer }, false) => {
                        // Pieces may list the loop from another corner or
                        // the other way round (a mirrored revolution).
                        let mut key = outer.clone();
                        key.sort_unstable();
                        key.dedup();
                        Some((first_face[k] + i, key))
                    }
                    _ => None,
                })
                .collect()
        };
        let ends = caps(a, true);
        let starts = caps(b, false);
        if ends.len() != starts.len() {
            return Err(failed());
        }
        for (fa, outer) in &ends {
            let &(fb, _) = starts.iter().find(|(_, o)| o == outer).ok_or_else(failed)?;
            removed[*fa] = true;
            removed[fb] = true;
            let va = loop_vertices(&s, *fa);
            for vb in loop_vertices(&s, fb) {
                let p = s.vertices[vb];
                let &to = va
                    .iter()
                    .min_by(|x, y| {
                        s.vertices[**x]
                            .distance(p)
                            .total_cmp(&s.vertices[**y].distance(p))
                    })
                    .ok_or_else(failed)?;
                if s.vertices[to].distance(p) > MATCH {
                    return Err(failed());
                }
                vmap.insert(vb, to);
            }
            let ea = loop_edges(&s, *fa);
            for eb in loop_edges(&s, fb) {
                let (sb, tb) = (vmap[&s.edges[eb].start], vmap[&s.edges[eb].end]);
                let m = mid(&s, eb);
                let found = ea.iter().copied().find(|&e| {
                    let edge = &s.edges[e];
                    let same = (edge.start == sb && edge.end == tb)
                        || (edge.start == tb && edge.end == sb);
                    same && mid(&s, e).distance(m) <= MATCH
                });
                let e = found.ok_or_else(failed)?;
                emap.insert(eb, (e, s.edges[e].start != sb));
            }
        }
    }
    // Edges and vertices of the later pieces take the earlier ones'.
    for e in &mut s.edges {
        e.start = *vmap.get(&e.start).unwrap_or(&e.start);
        e.end = *vmap.get(&e.end).unwrap_or(&e.end);
    }
    for f in &mut s.faces {
        for lp in &mut f.loops {
            for ce in lp.iter_mut() {
                if let Some(&(e, flipped)) = emap.get(&ce.edge) {
                    *ce = CoEdge {
                        edge: e,
                        reversed: ce.reversed ^ flipped,
                    };
                }
            }
        }
    }
    let keep: Vec<FaceId> = (0..s.faces.len()).filter(|&f| !removed[f]).collect();
    let (solid, map) = rebuild(&s, &keep);
    let tags = map
        .iter()
        .map(|&f| match &tags[f] {
            FaceTag::Side { curve } => SweepTag::Side {
                curve: *curve,
                segment: pieces[piece_of[f]].segment,
            },
            FaceTag::StartCap { outer } => SweepTag::StartCap {
                outer: outer.clone(),
            },
            FaceTag::EndCap { outer } => SweepTag::EndCap {
                outer: outer.clone(),
            },
        })
        .collect();
    Ok((solid, tags))
}

/// The shells swept by the holes of `regions` put into the lumps of their
/// outer boundaries: with a closed center curve no cap joins them.
pub(super) fn voids(
    solid: &mut Solid,
    tags: &[SweepTag],
    regions: &[Region],
) -> Result<(), SweepError> {
    if regions.iter().all(|r| r.holes.is_empty()) {
        return Ok(());
    }
    let mut lumps: Vec<Vec<usize>> = vec![Vec::new(); regions.len()];
    for (sh, shell) in solid.shells.iter().enumerate() {
        let curve = shell.faces.iter().find_map(|&f| match &tags[f] {
            SweepTag::Side { curve, .. } => Some(*curve),
            _ => None,
        });
        let curve = curve.ok_or(SweepError::Unsupported("a shell of no curve"))?;
        for (r, region) in regions.iter().enumerate() {
            if region.outer.src.contains(&curve) {
                lumps[r].insert(0, sh);
            } else if region.holes.iter().any(|h| h.src.contains(&curve)) {
                lumps[r].push(sh);
            }
        }
    }
    solid.lumps = lumps.into_iter().map(|shells| Lump { shells }).collect();
    Ok(())
}

/// The faces `keep` of `s` as a solid of their own: one lump with one shell
/// per set of faces joined by edges. Returns the input face of every face.
fn rebuild(s: &Solid, keep: &[FaceId]) -> (Solid, Vec<FaceId>) {
    // Components by shared edges.
    let mut parent: Vec<usize> = (0..keep.len()).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut by_edge: HashMap<EdgeId, usize> = HashMap::new();
    for (k, &f) in keep.iter().enumerate() {
        for ce in s.faces[f].loops.iter().flatten() {
            if let Some(&other) = by_edge.get(&ce.edge) {
                let (ra, rb) = (root(&mut parent, k), root(&mut parent, other));
                if ra != rb {
                    parent[ra.max(rb)] = ra.min(rb);
                }
            } else {
                by_edge.insert(ce.edge, k);
            }
        }
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for k in 0..keep.len() {
        let r = root(&mut parent, k);
        match groups.iter_mut().find(|g| g.0 == r) {
            Some(g) => g.1.push(k),
            None => groups.push((r, vec![k])),
        }
    }
    let mut out = Solid::default();
    let mut vertex = vec![usize::MAX; s.vertices.len()];
    let mut edge = vec![usize::MAX; s.edges.len()];
    let mut map = Vec::new();
    for (_, members) in groups {
        let mut shell = Vec::new();
        for k in members {
            let f = keep[k];
            let face = &s.faces[f];
            let mut loops = Vec::new();
            for lp in &face.loops {
                let mut new_loop = Vec::new();
                for ce in lp {
                    if edge[ce.edge] == usize::MAX {
                        let e = &s.edges[ce.edge];
                        for v in [e.start, e.end] {
                            if vertex[v] == usize::MAX {
                                vertex[v] = out.add_vertex(s.vertices[v]);
                            }
                        }
                        edge[ce.edge] = out.add_edge(
                            e.curve.clone(),
                            [e.t0, e.t1],
                            vertex[e.start],
                            vertex[e.end],
                            e.seam,
                        );
                    }
                    new_loop.push(CoEdge {
                        edge: edge[ce.edge],
                        reversed: ce.reversed,
                    });
                }
                loops.push(new_loop);
            }
            shell.push(out.add_face(face.surface.clone(), face.reversed, loops));
            map.push(f);
        }
        out.shells.push(Shell { faces: shell });
        out.lumps.push(Lump {
            shells: vec![out.shells.len() - 1],
        });
    }
    (out, map)
}
