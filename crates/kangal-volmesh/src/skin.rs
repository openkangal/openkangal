// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface triangulation ("skin") the volume mesh must conform to.
//!
//! Triangles ("subfaces") belong to one B-rep face and are oriented with
//! their right-hand normal out of the material. Edges of the skin that lie on
//! B-rep edges are **segments**: they are never flipped, and they are split
//! on the exact curve at the parameter midpoint. Other skin edges are split
//! at their midpoint projected onto the exact surface of their face, and may
//! be flipped (Lawson's flips) to make the face triangulation Delaunay.
//!
//! The skin is built from the B-rep vertices, edge points spaced by the
//! size field and the kernel's constrained face triangulation, then refined
//! to the size field and the sag. Once the tetrahedralisation exists, every
//! new skin point is inserted in it too, and every subface or segment a
//! cavity removed is queued for the recovery check ([`crate::recovery`]).
//! Design: `docs/design/simulation-core.md`.

use crate::delaunay::{face_key, NONE};
use crate::divisions;
use crate::failure::FailedIn;
use crate::mesher::{Item, Mesher, On};
use crate::stop::stoppable;
use crate::{HashMap, MeshError};
use glam::DVec3;
use kangal_geom::surface::Surface;
use std::f64::consts::PI;

/// A skin triangle.
#[derive(Clone, Copy, Debug)]
pub struct Sub {
    pub v: [u32; 3],
    pub face: u32,
    pub alive: bool,
}

/// A skin edge on a B-rep edge, with the curve parameters of its ends.
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub v: [u32; 2],
    pub edge: u32,
    pub t: [f64; 2],
    /// A piece of an edge with a given number of divisions: only the
    /// boundary recovery may split it.
    pub fixed: bool,
    pub alive: bool,
}

#[inline]
pub fn ekey(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// A place as a key: the same only for the same numbers.
fn bits(p: DVec3) -> [u64; 3] {
    p.to_array().map(f64::to_bits)
}

/// A skin triangle leans at most so far (cosine) from the surface at its
/// corners: a facet over a third of a circle has 0.5 there.
const FACING: f64 = 0.3;

impl Mesher<'_> {
    pub(crate) fn add_sub(&mut self, v: [u32; 3], face: u32) -> u32 {
        let id = if let Some(id) = self.sub_free.pop() {
            self.subs[id as usize] = Sub {
                v,
                face,
                alive: true,
            };
            id
        } else {
            self.subs.push(Sub {
                v,
                face,
                alive: true,
            });
            (self.subs.len() - 1) as u32
        };
        self.sub_key.insert(crate::delaunay::face_key(v), id);
        for i in 0..3 {
            let e = ekey(v[i], v[(i + 1) % 3]);
            let slot = self.edges.entry(e).or_insert([NONE, NONE]);
            if slot[0] == NONE {
                slot[0] = id;
            } else {
                slot[1] = id;
            }
        }
        self.recent.push(id);
        if self.dt_active {
            self.queue.push(Item::Sub(id));
        }
        id
    }

    pub(crate) fn remove_sub(&mut self, id: u32) {
        let s = self.subs[id as usize];
        if !s.alive {
            return;
        }
        self.subs[id as usize].alive = false;
        self.sub_free.push(id);
        self.sub_key.remove(&crate::delaunay::face_key(s.v));
        for i in 0..3 {
            let e = ekey(s.v[i], s.v[(i + 1) % 3]);
            if let Some(slot) = self.edges.get_mut(&e) {
                if slot[0] == id {
                    slot[0] = slot[1];
                    slot[1] = NONE;
                } else if slot[1] == id {
                    slot[1] = NONE;
                }
                if slot[0] == NONE {
                    self.edges.remove(&e);
                }
            }
        }
    }

    pub(crate) fn add_seg(&mut self, v: [u32; 2], edge: u32, t: [f64; 2], fixed: bool) -> u32 {
        self.segs.push(Seg {
            v,
            edge,
            t,
            fixed,
            alive: true,
        });
        let id = (self.segs.len() - 1) as u32;
        self.seg_key.insert(ekey(v[0], v[1]), id);
        if self.dt_active {
            self.queue.push(Item::Seg(id));
        }
        id
    }

    /// The subfaces holding edge `(a, b)`.
    pub(crate) fn subs_of_edge(&self, a: u32, b: u32) -> Vec<u32> {
        match self.edges.get(&ekey(a, b)) {
            Some(s) => s.iter().copied().filter(|&x| x != NONE).collect(),
            None => Vec::new(),
        }
    }

    /// Split skin edge `(a, b)`: on its curve when it is a segment, else on
    /// the surface. Pieces of curved edges in the way of the new point are
    /// split before it ([`crate::bulge`]). Returns the last new vertex, or
    /// `None` when the edge is gone.
    pub(crate) fn split_edge(&mut self, a: u32, b: u32) -> Option<u32> {
        let mut last = None;
        if let Some(&s) = self.seg_key.get(&ekey(a, b)) {
            return Some(self.split_segment(s));
        }
        let (pa, pb) = (self.pt(a), self.pt(b));
        let (f, m) = loop {
            let Some(&s) = self.subs_of_edge(a, b).first() else {
                return last;
            };
            let f = self.subs[s as usize].face;
            let m = self.middle_on_face(f, [a, b], 0.5 * pa.distance(pb));
            match self.bulge_at(a, b, m) {
                Some(piece) => last = Some(self.split_segment(piece)),
                None => break (f, m),
            }
        };
        let v = self.new_vertex(m, On::Face(f));
        self.split_with(a, b, v);
        Some(v)
    }

    /// Split segment `s` at its parameter midpoint.
    pub(crate) fn split_segment(&mut self, s: u32) -> u32 {
        let seg = self.segs[s as usize];
        self.split_segment_at(s, 0.5 * (seg.t[0] + seg.t[1]))
    }

    /// Split segment `s` at parameter `tm`, between those of its ends.
    pub(crate) fn split_segment_at(&mut self, s: u32, tm: f64) -> u32 {
        let seg = self.segs[s as usize];
        let (pa, pb) = (self.pt(seg.v[0]), self.pt(seg.v[1]));
        let mut m = self.along_segment(&seg, tm);
        if !m.is_finite() || m.distance((pa + pb) * 0.5) > pa.distance(pb) {
            m = (pa + pb) * 0.5;
        }
        let v = self.new_vertex(m, On::Edge(seg.edge));
        self.part_segment(s, v, tm);
        self.split_with(seg.v[0], seg.v[1], v);
        v
    }

    /// Two segments through vertex `v`, at parameter `tm`, for segment `s`.
    pub(crate) fn part_segment(&mut self, s: u32, v: u32, tm: f64) {
        let seg = self.segs[s as usize];
        self.segs[s as usize].alive = false;
        self.seg_key.remove(&ekey(seg.v[0], seg.v[1]));
        self.add_seg([seg.v[0], v], seg.edge, [seg.t[0], tm], seg.fixed);
        self.add_seg([v, seg.v[1]], seg.edge, [tm, seg.t[1]], seg.fixed);
    }

    /// Replace the subfaces on edge `(a, b)` by two each through vertex `m`,
    /// insert `m` in the tetrahedralisation when there is one, and restore
    /// the face triangulations around it by flips. An edge of one of two sides
    /// that are to be alike is split on the other too ([`crate::turned`]).
    pub(crate) fn split_with(&mut self, a: u32, b: u32, m: u32) {
        let twins = self.twins_of_edge(a, b);
        let mut link = self.replace_edge(a, b, m);
        if self.dt_active {
            self.insert_boundary_vertex(m);
        }
        for twin in twins {
            link.extend(self.split_twin(twin, m));
        }
        self.legalize(link);
    }

    /// Two subfaces through vertex `m` for each on edge `(a, b)`; the edges
    /// around them.
    pub(crate) fn replace_edge(&mut self, a: u32, b: u32, m: u32) -> Vec<(u32, u32)> {
        let mut link = Vec::new();
        for s in self.subs_of_edge(a, b) {
            let sub = self.subs[s as usize];
            // Rotate so the split edge is v0 -> v1.
            let i = (0..3)
                .find(|&i| {
                    let (x, y) = (sub.v[i], sub.v[(i + 1) % 3]);
                    ekey(x, y) == ekey(a, b)
                })
                .expect("edge of the subface");
            let (x, y, c) = (sub.v[i], sub.v[(i + 1) % 3], sub.v[(i + 2) % 3]);
            self.remove_sub(s);
            self.add_sub([x, m, c], sub.face);
            self.add_sub([m, y, c], sub.face);
            link.push((x, c));
            link.push((c, y));
        }
        link
    }

    /// Flip skin edges of `queue` (and the edges that flips expose) towards
    /// a Delaunay face triangulation. Before the tetrahedralisation exists
    /// the plain criterion is used; afterwards a flip is made only when the
    /// tetrahedralisation already holds both new triangles.
    pub(crate) fn legalize(&mut self, mut queue: Vec<(u32, u32)>) {
        // Flips towards Delaunay end by themselves in a plane. On a bent face they
        // may turn in a circle: the bound goes with the edges there are to look at,
        // so that no part of a large skin is left as it was.
        let mut left = 10_000 + 50 * queue.len();
        while let Some((x, y)) = queue.pop() {
            // The next step of the mesher tells that it was stopped.
            if left == 0 || (left % 1024 == 0 && self.opts.check_stop().is_err()) {
                break;
            }
            left -= 1;
            if let Some(new_edges) = self.try_flip(x, y, false) {
                queue.extend(new_edges);
            }
        }
    }

    /// Flip skin edge `(x, y)` when allowed (see [`Mesher::legalize`]);
    /// `force_dt`: flip whenever the tetrahedralisation holds the new
    /// triangles and not both old ones (recovery). Returns the four edges
    /// of the quad when flipped.
    pub(crate) fn try_flip(&mut self, x: u32, y: u32, force_dt: bool) -> Option<[(u32, u32); 4]> {
        if self.seg_key.contains_key(&ekey(x, y)) {
            return None;
        }
        let subs = self.subs_of_edge(x, y);
        if subs.len() != 2 {
            return None;
        }
        let (s1, s2) = (self.subs[subs[0] as usize], self.subs[subs[1] as usize]);
        if s1.face != s2.face {
            return None;
        }
        // s1 = (x, y, c) with x -> y, s2 = (y, x, d).
        let rot = |s: &Sub, from: u32, to: u32| -> Option<u32> {
            (0..3).find_map(|i| {
                (s.v[i] == from && s.v[(i + 1) % 3] == to).then_some(s.v[(i + 2) % 3])
            })
        };
        let (s1, s2, ids) = if rot(&s1, x, y).is_some() {
            (s1, s2, [subs[0], subs[1]])
        } else {
            (s2, s1, [subs[1], subs[0]])
        };
        let c = rot(&s1, x, y)?;
        let d = rot(&s2, y, x)?;
        if c == d || self.edges.contains_key(&ekey(c, d)) {
            return None;
        }
        let (px, py, pc, pd) = (self.pt(x), self.pt(y), self.pt(c), self.pt(d));
        let angle = |o: DVec3, p: DVec3, q: DVec3| {
            (p - o)
                .normalize_or_zero()
                .dot((q - o).normalize_or_zero())
                .clamp(-1.0, 1.0)
                .acos()
        };
        let sum = angle(pc, px, py) + angle(pd, py, px);
        let delaunay_better = sum > PI + 1e-6;
        // Never trade a good skin for a worse one beyond co-circular ties:
        // a needle triangle cannot be recovered by splitting.
        let not_worse = sum > PI - 1e-6;
        // The skin stays a Delaunay triangulation of each face: that is
        // what lets recovery by splitting terminate. Recovery only breaks
        // co-circular ties the triangulation's way (Lawson style: it lacks
        // x-y and holds c-d); a needle could never be recovered.
        let flip = if force_dt && self.dt_active {
            let new_in =
                self.dt.find_face(x, d, c).is_some() && self.dt.find_face(d, y, c).is_some();
            let old_in =
                self.dt.find_face(x, y, c).is_some() && self.dt.find_face(y, x, d).is_some();
            let towards = !self.dt.has_edge(x, y) && self.dt.has_edge(c, d);
            !old_in && (new_in || towards) && not_worse && self.twin_may_flip(s1.face, [x, y, c, d])
        } else {
            delaunay_better
        };
        if !flip || !self.faces_the_surface(s1.face, [x, y, c, d]) {
            return None;
        }
        self.turn_diagonal(ids, s1.face, [x, y, c, d]);
        self.flip_twin(s1.face, [x, y, c, d]);
        Some([(x, d), (d, y), (y, c), (c, x)])
    }

    /// The subfaces `subs`, `x y c` and `y x d` of `face`, become `x d c` and
    /// `d y c`.
    pub(crate) fn turn_diagonal(&mut self, subs: [u32; 2], face: u32, [x, y, c, d]: [u32; 4]) {
        subs.into_iter().for_each(|s| self.remove_sub(s));
        self.add_sub([x, d, c], face);
        self.add_sub([d, y, c], face);
    }

    /// Do the triangles `x d c` and `d y c` look the way face `f` does at
    /// their corners, or at least as well as `x y c` and `y x d`, which they
    /// replace? The corners lie on the surface. Between them the surface has
    /// no say: the middle of a chord across a bore is on its axis, where no
    /// normal means anything, and a flip there would close the bore.
    fn faces_the_surface(&self, f: u32, [x, y, c, d]: [u32; 4]) -> bool {
        let plane = matches!(self.solid.faces[f as usize].surface, Surface::Plane(_));
        let ids = [x, y, c, d];
        let p = ids.map(|v| self.pt(v));
        let n = match plane {
            true => [self.face_normal(f, p[0]); 4],
            false => p.map(|p| self.normal_at_vertex(f, p)),
        };
        // The cosine of the largest lean at a corner, over two triangles.
        let least = |pair: [[usize; 3]; 2]| {
            pair.iter().fold(1.0f64, |least, t| {
                let [a, b, c] = t.map(|i| p[i]);
                let cr = (b - a).cross(c - a);
                let l = cr.length();
                if l <= 1e-14 * (b - a).length_squared().max(1e-300) {
                    return -1.0;
                }
                // A corner on a pole or an apex has no normal.
                let known = t.iter().map(|&i| n[i]).filter(|n| n.is_finite());
                known.fold(least, |least, n| least.min(cr.dot(n) / l))
            })
        };
        let new = least([[0, 3, 2], [3, 1, 2]]);
        new >= FACING
    }

    /// Orientation-checked edge lengths of a subface: the longest edge.
    pub(crate) fn longest_edge(&self, s: u32) -> (u32, u32, f64) {
        let v = self.subs[s as usize].v;
        let mut best = (v[0], v[1], -1.0);
        for i in 0..3 {
            let (a, b) = (v[i], v[(i + 1) % 3]);
            let l = self.pt(a).distance(self.pt(b));
            if l > best.2 {
                best = (a, b, l);
            }
        }
        best
    }

    /// Size refinement of the skin before the volume exists: split edges
    /// longer than the local size (and curved-face edges whose midpoint is
    /// farther than the sag from the surface), longest first, with flips.
    pub(crate) fn refine_skin(&mut self) -> Result<(), MeshError> {
        use std::collections::BinaryHeap;
        #[derive(PartialEq)]
        struct E(f64, u32, u32);
        impl Eq for E {}
        impl PartialOrd for E {
            fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(o))
            }
        }
        impl Ord for E {
            fn cmp(&self, o: &Self) -> std::cmp::Ordering {
                self.0.total_cmp(&o.0)
            }
        }
        // First make every face Delaunay.
        let all: Vec<(u32, u32)> = self.edges.keys().copied().collect();
        self.legalize(all);
        let mut heap = BinaryHeap::new();
        let push = |m: &Mesher, heap: &mut BinaryHeap<E>, a: u32, b: u32| {
            if let Some(r) = m.edge_excess(a, b) {
                heap.push(E(r, a, b));
            }
        };
        let keys: Vec<(u32, u32)> = self.edges.keys().copied().collect();
        for (i, (a, b)) in keys.into_iter().enumerate() {
            if i % 256 == 0 {
                self.opts.check_stop()?;
            }
            push(self, &mut heap, a, b);
        }
        let mut count = 0usize;
        while let Some(E(_, a, b)) = heap.pop() {
            if !self.edges.contains_key(&ekey(a, b)) || self.edge_excess(a, b).is_none() {
                continue;
            }
            count += 1;
            if count > self.opts.max_nodes {
                break;
            }
            if count % 64 == 0 {
                self.opts.check_stop()?;
                self.check_growth(FailedIn::Surface)?;
            }
            self.recent.clear();
            if self.split_edge(a, b).is_none() {
                continue;
            }
            // Every edge of the triangles made by the split and its flips.
            let recent = std::mem::take(&mut self.recent);
            for &s in &recent {
                let sub = self.subs[s as usize];
                if !sub.alive {
                    continue;
                }
                for i in 0..3 {
                    push(self, &mut heap, sub.v[i], sub.v[(i + 1) % 3]);
                }
            }
        }
        Ok(())
    }

    /// How much skin edge `(a, b)` exceeds its target (ratio > 1), or
    /// `None` when it is fine.
    pub(crate) fn edge_excess(&self, a: u32, b: u32) -> Option<f64> {
        let segment = self.seg_key.get(&ekey(a, b));
        if segment.is_some_and(|&s| self.segs[s as usize].fixed) {
            return None;
        }
        let (pa, pb) = (self.pt(a), self.pt(b));
        let l = pa.distance(pb);
        if l <= 2.0 * self.hmin {
            return None;
        }
        let mid = (pa + pb) * 0.5;
        let h = self.size.at(mid);
        let mut r = l / (1.3 * h);
        // Beside an edge with few divisions the sag is given up as well.
        if self.size.lifted(mid) {
            return (r > 1.0).then_some(r);
        }
        r = r.max(self.off_chord(a, b) / self.sag);
        (r > 1.0).then_some(r)
    }
}

impl Mesher<'_> {
    /// The initial skin: edge samples as segments, faces from the kernel's
    /// face triangulation through those samples.
    pub(crate) fn build_skin(&mut self) -> Result<(), MeshError> {
        self.build_skin_of(&|_| true)?;
        self.check_closed()
    }

    /// The skin on some faces only, open where the others begin. All edges have
    /// their points.
    pub(crate) fn build_skin_of(
        &mut self,
        wanted: &dyn Fn(usize) -> bool,
    ) -> Result<(), MeshError> {
        let mut samples = self.sample_edges()?;
        self.begin_twins(&mut samples);
        let pts: Vec<Vec<DVec3>> = samples
            .iter()
            .map(|s| s.iter().map(|q| q.0).collect())
            .collect();
        let mut weld: HashMap<[u64; 3], u32> = HashMap::default();
        let solid = self.solid;
        // B-rep vertices first, then edge interiors.
        let mut vid = vec![NONE; solid.vertices.len()];
        for (e, edge) in solid.edges.iter().enumerate() {
            for vtx in [edge.start, edge.end] {
                if vid[vtx] == NONE {
                    let p = solid.vertices[vtx];
                    let v = self.new_vertex(p, On::Vertex(vtx as u32));
                    vid[vtx] = v;
                    weld.insert(bits(p), v);
                }
            }
            let s = &samples[e];
            let mut ids = vec![vid[edge.start]];
            for q in &s[1..s.len() - 1] {
                let v = self.new_vertex(q.0, On::Edge(e as u32));
                weld.insert(bits(q.0), v);
                ids.push(v);
            }
            ids.push(vid[edge.end]);
            let fixed = divisions::of_edge(&self.opts.divisions, e).is_some();
            for i in 0..ids.len() - 1 {
                if ids[i] != ids[i + 1] {
                    let t = [s[i].1, s[i + 1].1];
                    self.add_seg([ids[i], ids[i + 1]], e as u32, t, fixed);
                }
            }
        }
        // Only a start: `refine_skin` splits down to the size. A start finer
        // than the smallest size lets the edges be leaves needles beside
        // them that no splitting recovers.
        let segments = ((std::f64::consts::TAU / self.opts.turn()).ceil() as usize).clamp(8, 16);
        let tris = stoppable(self.opts, || {
            kangal_geom::tess::face_triangles(solid, &pts, segments)
        })?;
        let mut copies = Vec::new();
        for (f, tr) in tris.into_iter().enumerate().filter(|(f, _)| wanted(*f)) {
            let tr = tr.map_err(|e| MeshError::Surface(format!("face {f}: {e}")))?;
            match self.is_second_side(f as u32) {
                true => copies.push((f as u32, tr)),
                false => self.add_triangles(f as u32, &tr, &weld),
            }
        }
        if !self.copy_first_side() {
            for (f, tr) in &copies {
                self.add_triangles(*f, tr, &weld);
            }
        }
        self.growth_begins();
        Ok(())
    }

    /// The triangles `tr` of face `f` as subfaces; `weld` knows the vertices on
    /// edges by their places.
    fn add_triangles(&mut self, f: u32, tr: &[[DVec3; 3]], weld: &HashMap<[u64; 3], u32>) {
        let mut local: HashMap<[u64; 3], u32> = HashMap::default();
        for t in tr {
            let mut ids = [NONE; 3];
            for (k, p) in t.iter().enumerate() {
                let key = bits(*p);
                ids[k] = match weld.get(&key).or_else(|| local.get(&key)) {
                    Some(&v) => v,
                    None => {
                        let v = self.new_vertex(*p, On::Face(f));
                        local.insert(key, v);
                        v
                    }
                };
            }
            if ids[0] == ids[1] || ids[1] == ids[2] || ids[2] == ids[0] {
                continue;
            }
            if self.sub_key.contains_key(&face_key(ids)) {
                continue;
            }
            self.add_sub(ids, f);
        }
    }

    /// Every skin edge has two triangles, every segment is a skin edge.
    pub(crate) fn check_closed(&self) -> Result<(), MeshError> {
        for (&(a, b), s) in &self.edges {
            if s[1] == NONE {
                return Err(MeshError::Surface(format!(
                    "open skin edge at {:?}",
                    (self.pt(a) + self.pt(b)) * 0.5
                )));
            }
        }
        for s in self.segs.iter().filter(|s| s.alive) {
            if !self.edges.contains_key(&ekey(s.v[0], s.v[1])) {
                return Err(MeshError::Surface(format!(
                    "edge {} is not on the face triangulation",
                    s.edge
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "skin_tests.rs"]
mod tests;
