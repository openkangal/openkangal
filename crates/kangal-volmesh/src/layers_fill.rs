// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fills the room between faces and the mesh that stepped back from them
//! ([`crate::layers`]) with thin prisms, each cut into three tets.
//!
//! The cut of a prism goes from the lower to the higher number of its
//! columns, so two prisms side by side cut their common side the same way
//! (Dompierre et al. 1999, "How to subdivide pyramids, prisms and hexahedra
//! into tetrahedra"). Where a column is empty its two ends are one vertex
//! and the tets that would hold both are left out.
//!
//! Design: `docs/design/mesh-layers.md`.

use crate::delaunay::{Tet, NONE};
use crate::failure::FailedIn;
use crate::layers::{Columns, Layers};
use crate::layers_fold::{cut_prism, from_lowest};
use crate::mesher::{Mesher, On};
use crate::predicates::orient;
use crate::skin::{ekey, Sub};
use crate::{HashMap, MeshError};
use kangal_geom::surface::Surface;

/// The vertices of each column, from the face inwards; the last one is the
/// vertex that stepped back.
type Levels = HashMap<u32, Vec<u32>>;

impl Mesher<'_> {
    pub(crate) fn fill_layers(
        &mut self,
        layers: &Layers,
        columns: &Columns,
    ) -> Result<(), MeshError> {
        let layered = |s: &Sub| s.alive && layers.faces.contains(&(s.face as usize));
        let subs = (0..self.subs.len() as u32).filter(|s| layered(&self.subs[*s as usize]));
        let subs: Vec<u32> = subs.collect();
        let levels = self.new_vertices(layers, columns);
        let sides = self.free_sides(&subs);
        let edges = self.pieces_beside(&subs);
        let faces: Vec<Sub> = subs.iter().map(|s| self.subs[*s as usize]).collect();
        for s in subs {
            self.remove_sub(s);
        }
        for f in &faces {
            self.stack(f.v, &levels)?;
            self.follow_the_face(f, &levels);
            self.add_sub(f.v.map(|v| levels[&v][0]), f.face);
        }
        for ([a, b], face) in sides {
            self.side_wall(a, b, face, &levels);
        }
        // The edges of the layered faces are where the faces are.
        for s in edges {
            let old = self.segs[s as usize].v;
            self.seg_key.remove(&ekey(old[0], old[1]));
            let new = old.map(|v| levels[&v][0]);
            self.segs[s as usize].v = new;
            self.seg_key.insert(ekey(new[0], new[1]), s);
        }
        // Outside there was only what the Delaunay structure needed.
        for t in self.dt.tets.iter_mut().filter(|t| !t.inside) {
            t.alive = false;
        }
        self.dt.link_all();
        self.queue.clear();
        self.recent.clear();
        self.check_sides()
    }

    /// Makes the vertices of the columns. The one that stepped back lies on
    /// what its column runs on from now on.
    fn new_vertices(&mut self, layers: &Layers, columns: &Columns) -> Levels {
        let parts = layers.levels();
        let mut ids: Vec<u32> = columns.keys().copied().collect();
        ids.sort_unstable();
        let mut out = Levels::default();
        for v in ids {
            let c = &columns[&v];
            if c.is_empty() {
                out.insert(v, vec![v; parts.len()]);
                continue;
            }
            let mut stack = vec![self.new_vertex(c.start, self.on[v as usize])];
            let mut before = c.from;
            for part in &parts[1..parts.len() - 1] {
                let at = self.along(c, part * c.part);
                let straight = c.start + c.way * (part * c.part);
                let (p, t) = at.unwrap_or((straight, 0.0));
                let new = self.new_vertex(p, c.on);
                if let On::Edge(e) = c.on {
                    let last = stack[stack.len() - 1];
                    self.add_seg([last, new], e, [before, t], false);
                }
                before = t;
                stack.push(new);
            }
            if let On::Edge(e) = c.on {
                let t = self.along(c, c.part).map_or(before, |at| at.1);
                self.add_seg([stack[stack.len() - 1], v], e, [before, t], false);
            }
            stack.push(v);
            self.on[v as usize] = c.on;
            out.insert(v, stack);
        }
        out
    }

    /// The sides of the layered triangles `subs` that lie on another face,
    /// as that face runs along them.
    fn free_sides(&self, subs: &[u32]) -> Vec<([u32; 2], u32)> {
        let mut out = Vec::new();
        for &s in subs {
            let v = self.subs[s as usize].v;
            for i in 0..3 {
                let (a, b) = (v[i], v[(i + 1) % 3]);
                let beside = self.subs_of_edge(a, b).into_iter().find(|o| *o != s);
                if let Some(o) = beside.filter(|o| subs.binary_search(o).is_err()) {
                    out.push(([b, a], self.subs[o as usize].face));
                }
            }
        }
        out
    }

    /// The pieces of edges at the sides of the triangles `subs`.
    fn pieces_beside(&self, subs: &[u32]) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::new();
        for s in subs {
            let v = self.subs[*s as usize].v;
            let sides = [0, 1, 2].map(|i| ekey(v[i], v[(i + 1) % 3]));
            out.extend(sides.iter().filter_map(|e| self.seg_key.get(e)));
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The tets of all the prisms below the triangle `v`.
    fn stack(&mut self, v: [u32; 3], levels: &Levels) -> Result<(), MeshError> {
        let (v, rising) = from_lowest(v);
        let [a, b, c] = v.map(|v| &levels[&v]);
        for k in 0..a.len() - 1 {
            let (o, i) = ([a[k], b[k], c[k]], [a[k + 1], b[k + 1], c[k + 1]]);
            for t in cut_prism(o, i, rising) {
                self.add_tet(t)?;
            }
        }
        Ok(())
    }

    /// Says for the element edges below a curved face which edge of the
    /// face they follow ([`Mesher::mid_point`]): thin elements with one
    /// curved side and one straight would fold.
    fn follow_the_face(&mut self, f: &Sub, levels: &Levels) {
        if matches!(self.solid.faces[f.face as usize].surface, Surface::Plane(_)) {
            return;
        }
        for i in 0..3 {
            let (a, b) = (&levels[&f.v[i]], &levels[&f.v[(i + 1) % 3]]);
            let top = ekey(a[0], b[0]);
            let level = (1..a.len()).map(|k| (a[k], b[k]));
            let up = (1..a.len()).flat_map(|k| [(a[k - 1], b[k]), (a[k], b[k - 1])]);
            for (x, y) in level.chain(up) {
                if x != y && ekey(x, y) != top {
                    self.follows.insert(ekey(x, y), top);
                }
            }
        }
    }

    fn add_tet(&mut self, v: [u32; 4]) -> Result<(), MeshError> {
        let twice = (0..4).any(|i| v[i + 1..].contains(&v[i]));
        if twice {
            return Ok(());
        }
        let p = v.map(|x| self.pt(x));
        if orient(p[0], p[1], p[2], p[3]) <= 0.0 {
            return Err(self.fail_between(
                FailedIn::Layers,
                &v,
                "they fold over each other; make them thinner",
            ));
        }
        self.dt.tets.push(Tet {
            v,
            n: [NONE; 4],
            alive: true,
            inside: true,
            stamp: 0,
        });
        Ok(())
    }

    /// The triangles of face `face` between the columns `a` and `b`; the
    /// face runs from `a` to `b` along the layered one.
    fn side_wall(&mut self, a: u32, b: u32, face: u32, levels: &Levels) {
        let (left, right) = (&levels[&a], &levels[&b]);
        for k in 0..left.len() - 1 {
            let [a0, a1, b0, b1] = [left[k], left[k + 1], right[k], right[k + 1]];
            let two = if a < b {
                [[a0, b0, b1], [a0, b1, a1]]
            } else {
                [[a0, b0, a1], [b0, b1, a1]]
            };
            for t in two {
                if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
                    self.add_sub(t, face);
                }
            }
        }
    }
}
