// SPDX-License-Identifier: AGPL-3.0-or-later
//! Local changes of the connections that raise the worst shape of the tets
//! involved:
//!
//! * **edge removal**: the `n` tets around an inside edge are replaced by the
//!   `2 (n - 2)` tets over the best triangulation of the ring around it,
//!   found by dynamic programming (Klincsek 1980; Shewchuk 2002, "Two
//!   discrete optimization algorithms for the topological improvement of
//!   tetrahedral meshes"). For three tets this is the 3-2 flip, for four the
//!   4-4 flip;
//! * **2-3 flip** of an inside face;
//! * **peeling**: a sliver lying on one curved face with two of its triangles
//!   leaves the mesh, the skin taking the other diagonal.
//!
//! Skin edges and triangles are only ever changed by peeling.
//!
//! Design: `docs/design/mesher-robustness.md`.

use crate::delaunay::{face_key, NONE};
use crate::failure::FailedIn;
use crate::improve::better;
use crate::mesher::{Mesher, On};
use crate::shape::shape;
use crate::skin::ekey;
use glam::DVec3;
use kangal_field::TET_EDGES;

/// The most tets around an edge that is removed: beyond seven the ring's
/// triangulations are rarely better and their number grows with the cube.
const MAX_RING: usize = 7;

impl Mesher<'_> {
    /// Remove tet `t` by the first flip that gives a better worst shape;
    /// marks the vertices of the tets replaced.
    pub(crate) fn flip_away(&mut self, t: u32, changed: &mut [bool]) {
        let tet = self.dt.tets[t as usize];
        if !tet.alive || !tet.inside {
            return;
        }
        let _ = TET_EDGES
            .iter()
            .any(|&(i, j)| self.remove_edge(t, tet.v[i], tet.v[j], changed))
            || (0..4).any(|k| self.flip_23(t, k, changed));
    }

    fn shape_of(&self, v: [u32; 4]) -> f64 {
        shape(v.map(|x| self.pt(x)))
    }

    /// The ring of edge `(a, b)` starting at tet `t`: vertices `r` and tets
    /// `(a, b, r[i], r[i + 1])`, all positive. `None` when the edge is not
    /// inside or its ring is long.
    fn ring(&self, t: u32, a: u32, b: u32) -> Option<(Vec<u32>, Vec<u32>)> {
        let v = self.dt.tets[t as usize].v;
        let mut other = v.iter().copied().filter(|&x| x != a && x != b);
        let (c, d) = (other.next()?, other.next()?);
        let positive = self.shape_of([a, b, c, d]) >= 0.0;
        let mut ring = if positive { vec![c, d] } else { vec![d, c] };
        let mut tets = vec![t];
        let mut at = t;
        loop {
            let tet = &self.dt.tets[at as usize];
            let back = ring[ring.len() - 2];
            let next = tet.n[tet.v.iter().position(|&x| x == back)?];
            if next == NONE || !self.dt.tets[next as usize].inside {
                return None;
            }
            let front = ring[ring.len() - 1];
            let nv = self.dt.tets[next as usize].v;
            let e = nv
                .iter()
                .copied()
                .find(|&x| x != a && x != b && x != front)?;
            tets.push(next);
            if e == ring[0] {
                return Some((ring, tets));
            }
            if ring.len() == MAX_RING {
                return None;
            }
            ring.push(e);
            at = next;
        }
    }

    fn remove_edge(&mut self, t: u32, a: u32, b: u32, changed: &mut [bool]) -> bool {
        if self.edges.contains_key(&ekey(a, b)) {
            return false;
        }
        let Some((ring, tets)) = self.ring(t, a, b) else {
            return false;
        };
        // The ring runs counter-clockwise seen from b.
        let old = tets
            .iter()
            .map(|&t| self.shape_of(self.dt.tets[t as usize].v))
            .fold(f64::INFINITY, f64::min);
        let n = ring.len();
        // best[i][j]: the best worst shape over triangulations of the ring
        // part i..=j, with the apex it takes on side (i, j).
        let mut best = [[f64::INFINITY; MAX_RING]; MAX_RING];
        let mut apex = [[usize::MAX; MAX_RING]; MAX_RING];
        for span in 2..n {
            for i in 0..n - span {
                let j = i + span;
                let mut top = (f64::NEG_INFINITY, usize::MAX);
                for k in i + 1..j {
                    let bound = best[i][k].min(best[k][j]);
                    let floor = top.0.max(old);
                    if bound <= floor {
                        continue;
                    }
                    let (x, y, z) = (ring[i], ring[k], ring[j]);
                    let q = bound.min(self.shape_of([x, y, z, b]));
                    if q <= floor {
                        continue;
                    }
                    let q = q.min(self.shape_of([y, x, z, a]));
                    if q > floor {
                        top = (q, k);
                    }
                }
                best[i][j] = top.0;
                apex[i][j] = top.1;
            }
        }
        if !better(best[0][n - 1], old) {
            return false;
        }
        let mut new = Vec::with_capacity(2 * (n - 2));
        let mut todo = vec![(0, n - 1)];
        while let Some((i, j)) = todo.pop() {
            if j - i < 2 {
                continue;
            }
            let k = apex[i][j];
            let (x, y, z) = (ring[i], ring[k], ring[j]);
            new.push([x, y, z, b]);
            new.push([y, x, z, a]);
            todo.push((i, k));
            todo.push((k, j));
        }
        self.replace(&tets, &new, changed);
        true
    }

    /// Replace tet `t` and the one across its face `k` by three around the
    /// edge joining their apexes.
    fn flip_23(&mut self, t: u32, k: usize, changed: &mut [bool]) -> bool {
        let tet = self.dt.tets[t as usize];
        let o = tet.n[k];
        if o == NONE || !self.dt.tets[o as usize].inside {
            return false;
        }
        let f = self.dt.face(t, k);
        if self.sub_key.contains_key(&face_key(f)) {
            return false;
        }
        let other = self.dt.tets[o as usize];
        let Some(back) = self.dt.back(t, k) else {
            return false;
        };
        let (a, b) = (tet.v[k], other.v[back]);
        let old = self.shape_of(tet.v).min(self.shape_of(other.v));
        // The face looks outward from t: the new tets are positive exactly
        // when the segment a-b crosses it.
        let new = [0, 1, 2].map(|i| [f[i], f[(i + 1) % 3], a, b]);
        let mut q = f64::INFINITY;
        for v in new {
            q = q.min(self.shape_of(v));
            if !better(q, old) {
                return false;
            }
        }
        self.replace(&[t, o], &new, changed);
        true
    }

    /// Swap inside tets for new ones filling the same space and relink.
    fn replace(&mut self, old: &[u32], new: &[[u32; 4]], changed: &mut [bool]) {
        // Faces with their owner and the slot of the link: the outside
        // neighbours of the old group first.
        let mut open: Vec<([u32; 3], u32, usize)> = Vec::with_capacity(4 * new.len());
        for &t in old {
            for k in 0..4 {
                let nb = self.dt.tets[t as usize].n[k];
                if nb == NONE || old.contains(&nb) {
                    continue;
                }
                if let Some(back) = self.dt.back(t, k) {
                    open.push((face_key(self.dt.face(t, k)), nb, back));
                }
            }
            for v in self.dt.tets[t as usize].v {
                changed[v as usize] = true;
            }
            self.dt.tets[t as usize].alive = false;
        }
        let pattern = self.dt.tets[old[0] as usize];
        for (i, v) in new.iter().enumerate() {
            let id = old.get(i).copied().unwrap_or_else(|| {
                self.dt.tets.push(pattern);
                (self.dt.tets.len() - 1) as u32
            });
            let tet = &mut self.dt.tets[id as usize];
            tet.v = *v;
            tet.n = [NONE; 4];
            tet.alive = true;
            tet.inside = true;
            for k in 0..4 {
                let key = face_key(self.dt.face(id, k));
                if let Some(at) = open.iter().position(|x| x.0 == key) {
                    let (_, nb, back) = open.swap_remove(at);
                    self.dt.tets[id as usize].n[k] = nb;
                    self.dt.tets[nb as usize].n[back] = id;
                } else {
                    open.push((key, id, k));
                }
            }
            for &x in v {
                self.dt.hint[x as usize] = id;
            }
        }
        // The new tets fill another space: the skin was folded, and tets lay
        // in each other before.
        if !open.is_empty() && self.refusal.is_none() {
            let (stage, at) = (FailedIn::Quality, pattern.v);
            self.refusal = Some(self.fail_between(stage, &at, "elements lie in each other"));
        }
    }

    /// Take a sliver with two triangles on one curved face out of the mesh:
    /// the skin follows its two other triangles instead, whose corners lie
    /// on the surface just as well.
    pub(crate) fn peel(&mut self, t: u32, changed: &mut [bool]) {
        let tet = self.dt.tets[t as usize];
        if !tet.alive || !tet.inside {
            return;
        }
        let subs = [0, 1, 2, 3].map(|k| self.sub_key.get(&face_key(self.dt.face(t, k))).copied());
        let on: Vec<usize> = (0..4).filter(|&k| subs[k].is_some()).collect();
        let off: Vec<usize> = (0..4).filter(|&k| subs[k].is_none()).collect();
        let (&[i, j], &[x, y]) = (&on[..], &off[..]) else {
            return;
        };
        let (Some(s1), Some(s2)) = (subs[i], subs[j]) else {
            return;
        };
        let face = self.subs[s1 as usize].face;
        // The two triangles share the edge between the corners x and y.
        if self.subs[s2 as usize].face != face
            || self.seg_key.contains_key(&ekey(tet.v[x], tet.v[y]))
            || self.edges.contains_key(&ekey(tet.v[i], tet.v[j]))
            || self.is_twinned(On::Face(face))
        {
            return;
        }
        let inside = |k: usize| tet.n[k] != NONE && self.dt.tets[tet.n[k] as usize].inside;
        if !inside(x) || !inside(y) {
            return;
        }
        // Outward of the tet is inward of the material left behind it.
        let new = [x, y].map(|k| {
            let [a, b, c] = self.dt.face(t, k);
            [a, c, b]
        });
        let before = [s1, s2].map(|s| self.triangle_shape(self.subs[s as usize].v));
        for v in new {
            let p = v.map(|x| self.pt(x));
            let m = (p[1] - p[0]).cross(p[2] - p[0]);
            let n = self.normal_at_middle(face, p);
            let turned = !(m.dot(n) >= 0.8 * m.length());
            if turned || self.triangle_shape(v) < 0.5 * before[0].min(before[1]) {
                return;
            }
        }
        self.remove_sub(s1);
        self.remove_sub(s2);
        for v in new {
            self.add_sub(v, face);
        }
        self.dt.tets[t as usize].inside = false;
        for v in tet.v {
            changed[v as usize] = true;
        }
    }

    /// Area over the square of the longest side of a skin triangle.
    fn triangle_shape(&self, v: [u32; 3]) -> f64 {
        let p: [DVec3; 3] = v.map(|x| self.pt(x));
        let (a, b, c) = (p[1] - p[0], p[2] - p[0], p[2] - p[1]);
        let long = a
            .length_squared()
            .max(b.length_squared())
            .max(c.length_squared());
        a.cross(b).length() / long.max(f64::MIN_POSITIVE)
    }
}
