// SPDX-License-Identifier: AGPL-3.0-or-later
//! What changes one of the two sides changes the other at once.
//! Design: `docs/design/mesh-turned-sides.md`.

use crate::delaunay::face_key;
use crate::mesher::{Mesher, On};
use crate::skin::ekey;

/// The twin of a skin edge: the side the edge is on, and the ends there.
pub(crate) type TwinEdge = (usize, Option<[u32; 2]>);

const LOST: &str = "a change of the one had no counterpart on the other";

impl Mesher<'_> {
    /// The twins of skin edge `(a, b)`, one for each side it lies on.
    pub(crate) fn twins_of_edge(&self, a: u32, b: u32) -> Vec<TwinEdge> {
        let Some(t) = &self.twins else {
            return Vec::new();
        };
        let on = self.subs_of_edge(a, b);
        let lies = |side: usize| {
            let mut faces = on.iter().map(|s| self.subs[*s as usize].face);
            faces.any(|f| t.faces[side].contains_key(&f))
        };
        let sides = (0..2).filter(|side| lies(*side));
        sides.map(|side| (side, t.twins_of(side, [a, b]))).collect()
    }

    /// Splits the twin of an edge that was split at `m`. The skin edges around it
    /// that may have to be flipped.
    pub(crate) fn split_twin(&mut self, (side, ends): TwinEdge, m: u32) -> Vec<(u32, u32)> {
        let known = ends.filter(|[a, b]| self.edges.contains_key(&ekey(*a, *b)));
        let Some([a, b]) = known else {
            return self.split_alone(ends, side, m);
        };
        let Some(twin) = self.twin_place(a, b, side, m) else {
            self.part_twins(LOST);
            return Vec::new();
        };
        if let Some(t) = &mut self.twins {
            t.pair_vertices(side, m, twin);
        }
        let link = self.replace_edge(a, b, twin);
        if self.dt_active {
            self.insert_boundary_vertex(twin);
        }
        link
    }

    /// The edge has no twin that is still whole. On the axis that is as it
    /// should be: the edge was its own.
    fn split_alone(&mut self, ends: Option<[u32; 2]>, side: usize, m: u32) -> Vec<(u32, u32)> {
        let is_own = |v: u32| {
            let twins = self.twins.as_ref();
            twins.is_some_and(|t| t.vertices[side].get(&v) == Some(&v))
        };
        if ends.is_some_and(|e| e.into_iter().all(is_own)) {
            if let Some(t) = &mut self.twins {
                t.pair_vertices(side, m, m);
            }
        } else {
            self.part_twins(LOST);
        }
        Vec::new()
    }

    /// A new vertex on skin edge `(a, b)` where the twin of `m` belongs.
    fn twin_place(&mut self, a: u32, b: u32, side: usize, m: u32) -> Option<u32> {
        let p = self.twins.as_ref()?.turned.across(self.pt(m), side);
        if let Some(&s) = self.seg_key.get(&ekey(a, b)) {
            let seg = self.segs[s as usize];
            let edge = &self.solid.edges[seg.edge as usize];
            let (lo, hi) = (seg.t[0].min(seg.t[1]), seg.t[0].max(seg.t[1]));
            let t = edge.curve.project_in(p, lo, hi);
            let own = edge.eval(t);
            if !(lo < t && t < hi && own.is_finite()) {
                return None;
            }
            let v = self.new_vertex(own, On::Edge(seg.edge));
            self.part_segment(s, v, t);
            return Some(v);
        }
        let first = *self.subs_of_edge(a, b).first()?;
        let face = self.subs[first as usize].face;
        let reach = 0.5 * self.pt(a).distance(self.pt(b));
        let own = self.project_face(face, p, reach);
        Some(self.new_vertex(own, On::Face(face)))
    }

    /// The quad around the diagonal `x y` of face `face`, with the corners `c`
    /// and `d` beside it, as it lies on the other side.
    fn twin_quad(&self, face: u32, [x, y, c, d]: [u32; 4]) -> Option<(u32, Option<[u32; 4]>)> {
        let t = self.twins.as_ref()?;
        let side = (0..2).find(|s| t.faces[*s].contains_key(&face))?;
        // Seen from outside it runs the other way.
        Some((t.faces[side][&face], t.twins_of(side, [y, x, c, d])))
    }

    /// May the tetrahedra have this diagonal flipped? Not when those of the other
    /// side hold the triangles as they are: each side would undo it for ever.
    pub(crate) fn twin_may_flip(&self, face: u32, quad: [u32; 4]) -> bool {
        let Some((_, Some([x, y, c, d]))) = self.twin_quad(face, quad) else {
            return true;
        };
        let held = |a, b, c| self.dt.find_face(a, b, c).is_some();
        !(held(x, y, c) && held(y, x, d))
    }

    /// Flips the diagonal of the twin of a quad that was flipped.
    pub(crate) fn flip_twin(&mut self, face: u32, quad: [u32; 4]) {
        let Some((face, twin)) = self.twin_quad(face, quad) else {
            return;
        };
        let subs = twin.and_then(|[x, y, c, d]| {
            let free = !self.edges.contains_key(&ekey(c, d));
            let of = |v: [u32; 3]| self.sub_key.get(&face_key(v)).copied();
            let both = [of([x, y, c])?, of([y, x, d])?];
            free.then_some(([x, y, c, d], both))
        });
        match subs {
            Some((quad, subs)) => self.turn_diagonal(subs, face, quad),
            None => self.part_twins(LOST),
        }
    }
}
