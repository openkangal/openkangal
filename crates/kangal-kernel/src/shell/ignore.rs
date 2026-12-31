// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces left out of a solid, their neighbours extended over them
//! (docs/design/shell.md §1.5): the kernel step of a shell's faces to ignore
//! (*Faces to ignore*).
//!
//! A face that cannot be offset (a convex round thinner than the wall, a
//! small free-form face) is left out before the offset: its neighbours are
//! extended until they meet, as if the face had never been made. The face
//! must be a **strip**: one loop, two *rails* (its edges with the two faces
//! that will meet) and at most one *end* edge between them on each side (a
//! cap face, a seam, or nothing where the rails already meet). A round
//! along an edge, a round around a cylinder's rim and a chain of rounds
//! are strips; a corner blend (three rails) is not.
//!
//! Faces that together stand on others as an **island** are left out as they
//! are: a boss, a pocket or a hole whose whole border is loops of faces that
//! stay. The loops go with it and nothing need be extended.
//!
//! The step is topological first (the end edges collapse into vertices,
//! the two rails become one edge between the two neighbours), then the
//! geometry is refitted like an offset of zero ([`super::offset::rebuild`]):
//! every vertex where its faces' surfaces meet, every edge where its two
//! faces meet, the result checked deeply.

use super::offset::{rebuild, OffsetError};
use super::tangent_edge;
use crate::brep::{CoEdge, EdgeId, FaceId, Solid, VertexId};
use crate::surface::Surface;
use crate::tol;
use glam::DVec2;
use std::fmt;

/// A solid with faces left out.
#[derive(Clone, Debug, PartialEq)]
pub struct Removed {
    pub solid: Solid,
    /// For every face of `solid`, the input face it is.
    pub faces: Vec<FaceId>,
}

/// Why faces could not be left out. Variants name input faces.
#[derive(Clone, Debug, PartialEq)]
pub enum RemoveFaceError {
    UnknownFace(FaceId),
    /// The face is not a strip between two other faces (holes in it, more
    /// than four edges, or no two distinct neighbours to extend).
    NotAStrip {
        face: FaceId,
    },
    /// The neighbours, extended, do not close over the faces (they do not
    /// meet, or meet only by crossing other faces).
    DoesNotClose {
        faces: Vec<FaceId>,
    },
}

impl fmt::Display for RemoveFaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RemoveFaceError::UnknownFace(face) => {
                write!(f, "face {face} is not a face of the solid")
            }
            RemoveFaceError::NotAStrip { face } => {
                write!(f, "face {face} is not a strip between two faces")
            }
            RemoveFaceError::DoesNotClose { faces } => {
                write!(
                    f,
                    "the neighbours of faces {faces:?} do not close over them"
                )
            }
        }
    }
}

impl std::error::Error for RemoveFaceError {}

/// `solid` without the faces `remove`, their neighbours extended over them
/// (see the module documentation). Passes the deep check.
pub fn remove_faces(solid: &Solid, remove: &[FaceId]) -> Result<Removed, RemoveFaceError> {
    crate::diag::refused(module_path!(), "remove_faces", remove_in(solid, remove))
}

/// The working copy: the solid with dead faces, edges and vertices marked.
struct Work {
    s: Solid,
    face_dead: Vec<bool>,
    edge_dead: Vec<bool>,
    vertex_dead: Vec<bool>,
}

impl Work {
    /// The live faces that use edge `e`, once per use.
    fn users(&self, e: EdgeId) -> Vec<FaceId> {
        let mut out = Vec::new();
        for (f, face) in self.s.faces.iter().enumerate() {
            if self.face_dead[f] {
                continue;
            }
            for l in &face.loops {
                out.extend(l.iter().filter(|c| c.edge == e).map(|_| f));
            }
        }
        out
    }

    /// The face across coedge `c` of face `f` (`f` itself across a seam).
    fn across(&self, f: FaceId, c: CoEdge) -> Option<FaceId> {
        let users = self.users(c.edge);
        users
            .iter()
            .copied()
            .find(|&g| g != f)
            .or_else(|| (users.len() == 2).then_some(f))
    }

    /// Vertex `gone` becomes `keep` everywhere.
    fn merge(&mut self, gone: VertexId, keep: VertexId) {
        if gone == keep {
            return;
        }
        for e in &mut self.s.edges {
            if e.start == gone {
                e.start = keep;
            }
            if e.end == gone {
                e.end = keep;
            }
        }
        self.vertex_dead[gone] = true;
    }

    /// The island `group` with the loops `rims` (a face and its loop) it
    /// stands in, taken out.
    fn leave_out(&mut self, input: &Solid, group: &[FaceId], rims: &[(FaceId, usize)]) {
        for &f in group {
            self.face_dead[f] = true;
            for c in input.faces[f].loops.iter().flatten() {
                let e = &input.edges[c.edge];
                self.edge_dead[c.edge] = true;
                (self.vertex_dead[e.start], self.vertex_dead[e.end]) = (true, true);
            }
        }
        // From the last, so the places of the others stay.
        let mut rims = rims.to_vec();
        rims.sort_unstable();
        for (g, l) in rims.into_iter().rev() {
            self.s.faces[g].loops.remove(l);
        }
    }

    /// The coedge of edge `e` taken out of face `g`'s loops.
    fn drop_use(&mut self, g: FaceId, e: EdgeId, of: FaceId) -> Result<(), RemoveFaceError> {
        for l in &mut self.s.faces[g].loops {
            if let Some(k) = l.iter().position(|c| c.edge == e) {
                l.remove(k);
                if l.is_empty() {
                    return Err(RemoveFaceError::NotAStrip { face: of });
                }
                return Ok(());
            }
        }
        Ok(())
    }
}

fn remove_in(solid: &Solid, remove: &[FaceId]) -> Result<Removed, RemoveFaceError> {
    let n = solid.faces.len();
    let mut pending = vec![false; n];
    for &f in remove {
        if f >= n {
            return Err(RemoveFaceError::UnknownFace(f));
        }
        pending[f] = true;
    }
    let mut w = Work {
        s: solid.clone(),
        face_dead: vec![false; n],
        edge_dead: vec![false; solid.edges.len()],
        vertex_dead: vec![false; solid.vertices.len()],
    };
    let mut order: Vec<FaceId> = remove.to_vec();
    order.dedup();
    for group in groups(solid, &pending) {
        if let Some(rims) = island(solid, &group, &pending) {
            w.leave_out(solid, &group, &rims);
        }
    }
    for &f in &order {
        if w.face_dead[f] {
            continue;
        }
        remove_one(&mut w, solid, f, &pending)?;
        pending[f] = false;
    }
    let (topo, faces) = compact(&w);
    let close = || RemoveFaceError::DoesNotClose {
        faces: order.clone(),
    };
    if topo.lumps.is_empty() || topo.faces.is_empty() {
        return Err(close());
    }
    let surfaces: Vec<_> = topo.faces.iter().map(|f| f.surface.clone()).collect();
    let zero = vec![0.0; topo.faces.len()];
    let solid = rebuild(&topo, &zero, &surfaces).map_err(|_: OffsetError| close())?;
    Ok(Removed { solid, faces })
}

/// The faces `of` in groups that hang together over edges.
fn groups(solid: &Solid, of: &[bool]) -> Vec<Vec<FaceId>> {
    let mut seen = vec![false; of.len()];
    let mut out = Vec::new();
    for first in (0..of.len()).filter(|&f| of[f]) {
        if seen[first] {
            continue;
        }
        seen[first] = true;
        let mut group = vec![first];
        let mut k = 0;
        while k < group.len() {
            for c in solid.faces[group[k]].loops.iter().flatten() {
                for g in solid.edge_faces(c.edge) {
                    if of[g] && !seen[g] {
                        seen[g] = true;
                        group.push(g);
                    }
                }
            }
            k += 1;
        }
        out.push(group);
    }
    out
}

/// The loops the faces `group` (of those marked `out`) stand in, when they
/// are an island: every loop that borders on them does so all along, and the
/// face it is of keeps another one.
fn island(solid: &Solid, group: &[FaceId], out: &[bool]) -> Option<Vec<(FaceId, usize)>> {
    let across = |c: &CoEdge, f: FaceId| {
        let faces = solid.edge_faces(c.edge);
        faces.into_iter().find(|&g| g != f).unwrap_or(f)
    };
    let mut around: Vec<FaceId> = Vec::new();
    for &f in group {
        for c in solid.faces[f].loops.iter().flatten() {
            let g = across(c, f);
            if !out[g] && !around.contains(&g) {
                around.push(g);
            }
        }
    }
    let mut rims = Vec::new();
    for g in around {
        let mut left = 0;
        for (l, ring) in solid.faces[g].loops.iter().enumerate() {
            match ring
                .iter()
                .filter(|c| group.contains(&across(c, g)))
                .count()
            {
                0 => left += 1,
                n if n == ring.len() => rims.push((g, l)),
                _ => return None,
            }
        }
        if left == 0 {
            return None;
        }
    }
    (!rims.is_empty()).then_some(rims)
}

/// The bosses on the plane faces of `solid` too thin for a wall of
/// `inside(face)` on every side: nothing of them can be hollow. Each as its
/// faces.
pub(super) fn solid_bosses(solid: &Solid, inside: &dyn Fn(FaceId) -> f64) -> Vec<Vec<FaceId>> {
    let mut out: Vec<Vec<FaceId>> = Vec::new();
    for (g, face) in solid.faces.iter().enumerate() {
        let Surface::Plane(plane) = &face.surface else {
            continue;
        };
        if face.loops.len() < 2 {
            continue;
        }
        let rings: Vec<Vec<DVec2>> = (face.loops.iter())
            .map(|ring| {
                let along = ring.iter().flat_map(|c| {
                    let e = &solid.edges[c.edge];
                    (0..24).map(move |k| e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 23.0))
                });
                along.map(|p| plane.project(p)).collect()
            })
            .collect();
        let size = |r: &[DVec2]| {
            let (lo, hi) = r
                .iter()
                .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(*p), hi.max(*p))
                });
            (hi - lo).length()
        };
        let whole = rings.iter().map(|r| size(r)).fold(0.0, f64::max);
        for (l, ring) in face.loops.iter().enumerate() {
            if size(&rings[l]) >= whole {
                continue;
            }
            // Everything behind the loop, unless that comes back to the face.
            let mut behind = vec![false; solid.faces.len()];
            let mut next: Vec<FaceId> = Vec::new();
            for c in ring {
                next.extend(solid.edge_faces(c.edge).into_iter().filter(|&f| f != g));
            }
            let mut comes_back = false;
            while let Some(f) = next.pop() {
                if std::mem::replace(&mut behind[f], true) {
                    continue;
                }
                for c in solid.faces[f].loops.iter().flatten() {
                    if ring.iter().any(|r| r.edge == c.edge) {
                        continue;
                    }
                    for h in solid.edge_faces(c.edge) {
                        comes_back |= h == g;
                        if h != g {
                            next.push(h);
                        }
                    }
                }
            }
            let group: Vec<FaceId> = (0..behind.len()).filter(|&f| behind[f]).collect();
            if comes_back || group.is_empty() {
                continue;
            }
            let wall = group
                .iter()
                .map(|&f| inside(f))
                .fold(f64::INFINITY, f64::min);
            // A boss, not a pocket: its faces reach out of the plane.
            let out_of = plane.normal() * if face.reversed { -1.0 } else { 1.0 };
            let up = group
                .iter()
                .flat_map(|&f| solid.faces[f].loops.iter().flatten())
                .map(|c| {
                    let e = &solid.edges[c.edge];
                    (e.eval(0.5 * (e.t0 + e.t1)) - plane.origin).dot(out_of)
                })
                .fold(0.0, f64::max);
            let thin_post = group.iter().any(|&f| {
                let face = &solid.faces[f];
                let Surface::Cylinder(c) = &face.surface else {
                    return false;
                };
                let turns = face
                    .loops
                    .iter()
                    .flatten()
                    .any(|c| solid.edges[c.edge].seam);
                turns && !face.reversed && c.radius <= wall + tol::LINEAR
            });
            let thin = thin_post || narrowest(&rings[l]) <= 2.0 * wall + tol::LINEAR;
            if up > tol::LINEAR && thin && !out.contains(&group) {
                out.push(group);
            }
        }
    }
    out
}

/// The smallest distance of two parallel lines the points lie between, of the
/// directions of their neighbours.
fn narrowest(ring: &[DVec2]) -> f64 {
    let n = ring.len();
    let widths = (0..n).filter_map(|i| {
        let across = (ring[(i + 1) % n] - ring[i]).try_normalize()?.perp();
        let (lo, hi) = (ring.iter().map(|p| p.dot(across)))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), d| {
                (lo.min(d), hi.max(d))
            });
        Some(hi - lo)
    });
    widths.fold(f64::INFINITY, f64::min)
}

/// Face `f` left out of the working solid: its end edges collapse, its two
/// rails become one edge. `input` is the untouched solid, for tangency.
fn remove_one(
    w: &mut Work,
    input: &Solid,
    f: FaceId,
    pending: &[bool],
) -> Result<(), RemoveFaceError> {
    let not_strip = RemoveFaceError::NotAStrip { face: f };
    if w.s.faces[f].loops.len() != 1 {
        return Err(not_strip);
    }
    let l = w.s.faces[f].loops[0].clone();
    let pairs: &[(usize, usize)] = match l.len() {
        2 => &[(0, 1)],
        3 => &[(0, 1), (1, 2), (2, 0)],
        4 => &[(0, 2), (1, 3)],
        _ => return Err(not_strip),
    };
    let len = l.len();
    // The coedges strictly between `a` and `b`, going round the loop.
    let between = |a: usize, b: usize| -> Vec<CoEdge> {
        let mut out = Vec::new();
        let mut k = (a + 1) % len;
        while k != b {
            out.push(l[k]);
            k = (k + 1) % len;
        }
        out
    };
    // The best pair of rails: both across live faces other than `f` and
    // each other, preferably faces that stay, tangent to `f` (a round's
    // rails), then the longer.
    let mut best: Option<(f64, usize, usize, FaceId, FaceId)> = None;
    for &(i, j) in pairs {
        let (Some(a), Some(b)) = (w.across(f, l[i]), w.across(f, l[j])) else {
            continue;
        };
        if a == f || b == f || a == b {
            continue;
        }
        let rail = |c: CoEdge, g: FaceId| -> f64 {
            let stays = if pending[g] { 0.0 } else { 2.0 };
            let tangent = if c.edge < input.edges.len()
                && g < input.faces.len()
                && input.edge_faces(c.edge).contains(&g)
                && tangent_edge(input, c.edge, f, g)
            {
                1.0
            } else {
                0.0
            };
            stays + tangent
        };
        let length = |c: CoEdge| {
            let e = &w.s.edges[c.edge];
            e.eval(e.t0).distance(e.eval(0.5 * (e.t0 + e.t1)))
                + e.eval(0.5 * (e.t0 + e.t1)).distance(e.eval(e.t1))
        };
        let score = 10.0 * (rail(l[i], a) + rail(l[j], b))
            + (length(l[i]) + length(l[j])) / (1.0 + length(l[i]) + length(l[j]));
        if best.as_ref().is_none_or(|b| score > b.0) {
            best = Some((score, i, j, a, b));
        }
    }
    let Some((_, i, j, _a, b)) = best else {
        return Err(not_strip);
    };
    let (ri, rj) = (l[i], l[j]);
    let v0 = w.s.coedge_start(ri);
    let v1 = w.s.coedge_end(ri);
    let v2 = w.s.coedge_start(rj);
    let v3 = w.s.coedge_end(rj);
    for (run, keep, gone) in [(between(i, j), v1, v2), (between(j, i), v0, v3)] {
        for c in run {
            if let Some(g) = w.across(f, c) {
                if g != f {
                    w.drop_use(g, c.edge, f)?;
                }
            }
            w.edge_dead[c.edge] = true;
        }
        w.merge(gone, keep);
    }
    // Face `b` now uses the first rail where it used the second, in the
    // direction `f` ran it (the second rail ran the other way in `f`, so
    // `b` ran it as `f` ran the first one).
    for lp in &mut w.s.faces[b].loops {
        for c in lp.iter_mut() {
            if c.edge == rj.edge {
                *c = ri;
            }
        }
    }
    w.edge_dead[rj.edge] = true;
    w.face_dead[f] = true;
    Ok(())
}

/// The working solid without its dead items, and for every face left the
/// input face it is.
fn compact(w: &Work) -> (Solid, Vec<FaceId>) {
    let s = &w.s;
    let mut vmap = vec![usize::MAX; s.vertices.len()];
    let mut vertices = Vec::new();
    for (v, &p) in s.vertices.iter().enumerate() {
        if !w.vertex_dead[v] {
            vmap[v] = vertices.len();
            vertices.push(p);
        }
    }
    let mut emap = vec![usize::MAX; s.edges.len()];
    let mut edges = Vec::new();
    for (e, edge) in s.edges.iter().enumerate() {
        if !w.edge_dead[e] {
            emap[e] = edges.len();
            let mut edge = edge.clone();
            edge.start = vmap[edge.start];
            edge.end = vmap[edge.end];
            edges.push(edge);
        }
    }
    let mut fmap = vec![usize::MAX; s.faces.len()];
    let mut faces = Vec::new();
    let mut origin = Vec::new();
    for (f, face) in s.faces.iter().enumerate() {
        if w.face_dead[f] {
            continue;
        }
        fmap[f] = faces.len();
        origin.push(f);
        let mut face = face.clone();
        for l in &mut face.loops {
            for c in l.iter_mut() {
                c.edge = emap[c.edge];
            }
        }
        faces.push(face);
    }
    let mut out = s.clone();
    out.vertices = vertices;
    out.edges = edges;
    out.faces = faces;
    for shell in &mut out.shells {
        shell.faces = shell
            .faces
            .iter()
            .filter(|&&f| !w.face_dead[f])
            .map(|&f| fmap[f])
            .collect();
    }
    (out, origin)
}
