// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tetrahedralisation of the skin vertices, conforming boundary recovery
//! and inside/outside classification. Design:
//! `docs/design/simulation-core.md`.
//!
//! **Recovery.** After the skin vertices are inserted, every segment and
//! subface must be an edge or face of the tetrahedralisation. A missing one
//! is first recovered by flipping the face triangulation to the diagonal the
//! tetrahedralisation already holds (cospherical points make the Delaunay
//! choice arbitrary); otherwise its longest edge is split on the exact
//! geometry and the new vertex inserted. Each split shrinks the boundary
//! triangles until their diametral spheres hold no other vertex, at which
//! point they are Delaunay and present (the conforming approach of the
//! Delaunay refinement literature: Shewchuk 1998, Si 2015 §4 for the
//! boundary conditions).

use crate::cavity::Cavity;
use crate::delaunay::{face_key, morton_order, InsertError, NONE, SUPER};
use crate::failure::FailedIn;
use crate::mesher::{Item, Mesher};
use crate::predicates::orient;
use crate::skin::ekey;
use crate::{HashMap, MeshError};
use glam::DVec3;

impl Mesher<'_> {
    /// Insert every skin vertex.
    pub(crate) fn tetrahedralize(&mut self) -> Result<(), MeshError> {
        // The skin alone may be past the limit: said at once.
        if self.dt.pts.len() > self.opts.max_nodes {
            return Err(MeshError::TooManyNodes(self.opts.max_nodes));
        }
        let mut ids: Vec<u32> = (SUPER..self.dt.pts.len() as u32).collect();
        ids.retain(|v| self.left_out.binary_search(v).is_err());
        if let Some(&v) = ids.iter().find(|&&v| !self.pt(v).is_finite()) {
            return Err(self.fail_between(FailedIn::Surface, &[v], "a point without coordinates"));
        }
        let pts: Vec<DVec3> = ids.iter().map(|&v| self.pt(v)).collect();
        let mut hint = NONE;
        for (n, i) in morton_order(&pts).into_iter().enumerate() {
            if n % 1024 == 0 {
                self.opts.check_stop()?;
            }
            let (new, _) = self
                .dt
                .insert_vertex(ids[i], hint)
                .map_err(|e| self.refused(ids[i], e))?;
            hint = new[0];
        }
        self.dt_active = true;
        self.queue.clear();
        for s in 0..self.subs.len() as u32 {
            if self.subs[s as usize].alive {
                self.queue.push(Item::Sub(s));
            }
        }
        for s in 0..self.segs.len() as u32 {
            if self.segs[s as usize].alive {
                self.queue.push(Item::Seg(s));
            }
        }
        Ok(())
    }

    /// Insert boundary vertex `v` (already on the skin) into the
    /// tetrahedralisation, set the sides of the new tets and queue the
    /// boundary pieces its cavity touched.
    pub(crate) fn insert_boundary_vertex(&mut self, v: u32) {
        let hint = self.dt.hint.get(v as usize).copied().unwrap_or(NONE);
        let p = self.pt(v);
        let res = self.dt.locate(p, hint).and_then(|t| self.dt.cavity(p, t));
        let cav = match res {
            Ok(c) => c,
            Err(e) => {
                // The skin holds the vertex already: `restore` ends here.
                let e = self.refused(v, e);
                self.refusal.get_or_insert(e);
                return;
            }
        };
        self.queue_cavity(&cav);
        let new = self.dt.commit(v, &cav);
        self.set_sides(v, &new);
        self.fresh.extend_from_slice(&new);
    }

    /// Why boundary vertex `v` is not in the tetrahedralisation.
    fn refused(&self, v: u32, why: InsertError) -> MeshError {
        let stage = FailedIn::Recovery;
        match why {
            InsertError::Duplicate(w) => {
                self.fail_between(stage, &[v, w], "two points of the surface coincide")
            }
            InsertError::Outside => self.fail_between(stage, &[v], "a point far outside the part"),
        }
    }

    /// Queue every subface and segment among the faces and edges of the
    /// cavity's tets: the only ones an insertion can remove.
    fn queue_cavity(&mut self, cav: &Cavity) {
        for &t in &cav.tets {
            let v = self.dt.tets[t as usize].v;
            for k in 0..4 {
                let f = self.dt.face(t, k);
                if let Some(&s) = self.sub_key.get(&face_key(f)) {
                    self.queue.push(Item::Sub(s));
                }
            }
            for &(a, b) in &kangal_field::TET_EDGES {
                if let Some(&s) = self.seg_key.get(&ekey(v[a], v[b])) {
                    self.queue.push(Item::Seg(s));
                }
            }
        }
    }

    /// Inside flags of tets made around vertex `p`: across a subface by
    /// orientation, otherwise the same as the tet across the base face.
    pub(crate) fn set_sides(&mut self, p: u32, new: &[u32]) {
        let pp = self.pt(p);
        for &t in new {
            let tet = self.dt.tets[t as usize];
            let base = self.dt.face(t, 3);
            let inside = if let Some(&s) = self.sub_key.get(&face_key(base)) {
                let v = self.subs[s as usize].v;
                orient(self.pt(v[0]), self.pt(v[1]), self.pt(v[2]), pp) < 0.0
            } else if tet.n[3] == NONE {
                false
            } else {
                self.dt.tets[tet.n[3] as usize].inside
            };
            self.dt.tets[t as usize].inside = inside && !tet.v.iter().any(|&x| x < SUPER);
        }
    }

    /// Process the recovery queue until every segment and subface is in the
    /// tetrahedralisation.
    pub(crate) fn restore(&mut self) -> Result<(), MeshError> {
        let budget = 40 * (self.subs.len() + self.segs.len()) + 100_000;
        let mut steps = 0usize;
        while let Some(item) = self.queue.pop() {
            steps += 1;
            if self.dt.pts.len() > self.opts.max_nodes {
                return Err(MeshError::TooManyNodes(self.opts.max_nodes));
            }
            self.check_growth(FailedIn::Recovery)?;
            if steps % 1024 == 0 {
                self.opts.check_stop()?;
            }
            if let Some(e) = self.refusal.take() {
                return Err(e);
            }
            if steps > budget {
                let reason = format!("no end after {steps} steps");
                return Err(match item {
                    Item::Seg(s) => self.fail_seg(s, reason),
                    Item::Sub(s) => self.fail_sub(s, reason),
                });
            }
            match item {
                Item::Seg(s) => {
                    let seg = self.segs[s as usize];
                    if !seg.alive || self.dt.has_edge(seg.v[0], seg.v[1]) {
                        continue;
                    }
                    self.check_tiny(seg.v[0], seg.v[1])?;
                    self.split_segment(s);
                }
                Item::Sub(s) => {
                    let sub = self.subs[s as usize];
                    if !sub.alive || self.dt.find_face(sub.v[0], sub.v[1], sub.v[2]).is_some() {
                        continue;
                    }
                    // A flip to the diagonal the tetrahedralisation holds.
                    let mut flipped = false;
                    for i in 0..3 {
                        let (x, y) = (sub.v[i], sub.v[(i + 1) % 3]);
                        if self.try_flip(x, y, true).is_some() {
                            flipped = true;
                            break;
                        }
                    }
                    if flipped {
                        continue;
                    }
                    let (a, b) = self.edge_to_split(s);
                    self.check_tiny(a, b)?;
                    self.split_edge(a, b);
                    self.queue.push(Item::Sub(s));
                }
            }
        }
        self.refusal.take().map_or(Ok(()), Err)
    }

    /// The longest edge of a missing triangle, passing over a piece of an
    /// edge with a given number of divisions while another edge is long
    /// enough to help.
    fn edge_to_split(&self, s: u32) -> (u32, u32) {
        let (a, b, longest) = self.longest_edge(s);
        let fixed = |a, b| {
            let seg = self.seg_key.get(&ekey(a, b));
            seg.is_some_and(|&s| self.segs[s as usize].fixed)
        };
        if !fixed(a, b) {
            return (a, b);
        }
        let v = self.subs[s as usize].v;
        (0..3)
            .map(|i| (v[i], v[(i + 1) % 3]))
            .filter(|&(x, y)| !fixed(x, y))
            .map(|(x, y)| (self.pt(x).distance(self.pt(y)), x, y))
            .filter(|&(l, ..)| l > 0.2 * longest)
            .max_by(|p, q| p.0.total_cmp(&q.0))
            .map_or((a, b), |(_, x, y)| (x, y))
    }

    fn check_tiny(&self, a: u32, b: u32) -> Result<(), MeshError> {
        let l = self.pt(a).distance(self.pt(b));
        if l < 1e-6 * self.opts.size {
            let reason = format!("a piece shrank to {l:.1e} without fitting");
            return Err(self.fail_between(FailedIn::Recovery, &[a, b], reason));
        }
        Ok(())
    }

    pub(crate) fn recover(&mut self) -> Result<(), MeshError> {
        self.restore()?;
        self.recent.clear();
        self.fresh.clear();
        Ok(())
    }

    /// The boundary of the inside tets is the skin: every subface is there
    /// with the inside on one side of it only, and nothing else separates
    /// inside from outside.
    pub(crate) fn check_boundary(&self) -> Result<(), MeshError> {
        let inside = |t: u32| t != NONE && self.dt.tets[t as usize].inside;
        for (s, sub) in self.subs.iter().enumerate().filter(|(_, s)| s.alive) {
            let Some((t, k)) = self.dt.find_face(sub.v[0], sub.v[1], sub.v[2]) else {
                return Err(self.fail_sub(s as u32, "a boundary triangle is missing"));
            };
            if inside(t) == inside(self.dt.tets[t as usize].n[k]) {
                return Err(self.fail_sub(s as u32, "the inside is on no side or on both"));
            }
        }
        for (t, tet) in self.dt.tets.iter().enumerate() {
            if !(tet.alive && tet.inside) {
                continue;
            }
            for k in 0..4 {
                let f = self.dt.face(t as u32, k);
                if !inside(tet.n[k]) && !self.sub_key.contains_key(&face_key(f)) {
                    let reason = "the boundary has a hole";
                    return Err(self.fail_between(FailedIn::Recovery, &f, reason));
                }
            }
        }
        Ok(())
    }

    /// Every face of the inside tets has one of them on each side, a skin
    /// triangle one alone. Else the vertices moved over the skin have folded
    /// it, and elements lie in each other although each is sound.
    pub(crate) fn check_sides(&self) -> Result<(), MeshError> {
        let mut owners: HashMap<[u32; 3], u8> = HashMap::default();
        for (t, tet) in self.dt.tets.iter().enumerate() {
            if tet.alive && tet.inside {
                for k in 0..4 {
                    let n = owners.entry(face_key(self.dt.face(t as u32, k)));
                    *n.or_default() += 1;
                }
            }
        }
        let right = |(f, n): &(&[u32; 3], &u8)| **n == 2 - u8::from(self.sub_key.contains_key(*f));
        match owners.iter().filter(|f| !right(f)).min() {
            None => Ok(()),
            Some((f, _)) => {
                Err(self.fail_between(FailedIn::Quality, f, "elements lie in each other"))
            }
        }
    }

    /// Flood the tets region by region, regions separated by subfaces; a
    /// region is outside when it touches the enclosing box, else its side
    /// follows from the orientation of a subface it touches.
    pub(crate) fn classify(&mut self) {
        let n = self.dt.tets.len();
        let mut region = vec![u32::MAX; n];
        let mut next = 0u32;
        for start in 0..n {
            if !self.dt.tets[start].alive || region[start] != u32::MAX {
                continue;
            }
            let mut members = vec![start as u32];
            region[start] = next;
            let mut side: Option<bool> = None;
            let mut touches_box = false;
            let mut i = 0;
            while i < members.len() {
                let t = members[i];
                i += 1;
                let tet = self.dt.tets[t as usize];
                if tet.v.iter().any(|&v| v < SUPER) {
                    touches_box = true;
                }
                for k in 0..4 {
                    let f = self.dt.face(t, k);
                    if let Some(&s) = self.sub_key.get(&face_key(f)) {
                        if side.is_none() {
                            let v = self.subs[s as usize].v;
                            let apex = self.pt(tet.v[k]);
                            side = Some(
                                orient(self.pt(v[0]), self.pt(v[1]), self.pt(v[2]), apex) < 0.0,
                            );
                        }
                        continue;
                    }
                    let nb = tet.n[k];
                    if nb != NONE && region[nb as usize] == u32::MAX {
                        region[nb as usize] = next;
                        members.push(nb);
                    }
                }
            }
            let inside = !touches_box && side.unwrap_or(false);
            for &t in &members {
                self.dt.tets[t as usize].inside = inside;
            }
            next += 1;
        }
    }
}
