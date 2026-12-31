// SPDX-License-Identifier: AGPL-3.0-or-later
//! Makes the surfaces of bodies and room consist of element faces: a point is
//! added
//!
//! * in the middle of a piece of an edge of a body that is no edge of an
//!   element and has no other point on it,
//! * where an edge of an element runs from the inside of a body to its
//!   outside, or from a point on its surface through it to the other side,
//! * where an element face between the inside and the outside of a body has
//!   its corners on different faces: there it cuts off a part of the body,
//! * in elements without volume.
//!
//! Every added point lies on the exact surface. Neighbours on a surface then
//! come closer until the Delaunay elements hold it (the idea of the
//! restricted Delaunay triangulation: Boissonnat and Oudot 2005, "Provably
//! good sampling and meshing of surfaces").

use super::build::Builder;
use super::near::{apart, PointTree};
use super::outside::sides_of_line;
use super::samples::Piece;
use crate::growth::{outgrown, AT_LEAST, TIMES};
use crate::{HashMap, MeshError};
use glam::DVec3;

/// Most rounds of adding points.
const ROUNDS: usize = 16;
/// Element faces with corners on different faces are looked at so often.
const DENTS: usize = 6;
/// An element with less than this part of the cube of its edges is flat.
const FLAT: f64 = 1e-7;
/// Added points of one round keep this part of the size from each other.
const GAP: f64 = 0.5;
/// A point nearer to one there is than this part of the size is not added.
const NEAR: f64 = 0.08;
/// Where an edge from a point on a surface is looked at for the other side.
const ALONG: [f64; 4] = [0.03, 0.125, 0.35, 0.7];
/// Pieces of edges are halved down to this part of the size.
const SHORTEST: f64 = 0.02;

/// A point to add with the owner whose surface it is on.
struct New {
    at: DVec3,
    on: Option<u32>,
}

impl Builder<'_> {
    pub(super) fn repair(&mut self) -> Result<(), MeshError> {
        let mut dents = 0;
        for _ in 0..ROUNDS {
            self.check_stop()?;
            if self.nodes.len() > self.opts.max_nodes {
                return Err(MeshError::TooManyNodes(self.opts.max_nodes));
            }
            let wanted = self.wanted as f64;
            if self.nodes.len() > (TIMES * wanted) as usize + AT_LEAST {
                return Err(MeshError::Recovery(outgrown(self.nodes.len(), wanted)));
            }
            let edges = self.edges();
            if self.split_pieces(&edges)? > 0 {
                continue;
            }
            let mut new = self.crossings(&edges);
            let crossed = !new.is_empty();
            if new.is_empty() && dents < DENTS {
                new = self.dents();
                dents += 1;
            }
            new.extend(self.flat());
            if self.add(new)? > 0 {
                continue;
            }
            // Too near to points there are: dents may still have room.
            if !crossed || dents == DENTS {
                break;
            }
            new = self.dents();
            dents += 1;
            if self.add(new)? == 0 {
                break;
            }
        }
        Ok(())
    }

    /// The edges of the elements, the lower number first.
    fn edges(&self) -> HashMap<(u32, u32), ()> {
        let mut out = HashMap::default();
        for t in 0..self.dt.tets.len() {
            let Some(v) = self.tet(t) else { continue };
            for a in 0..4 {
                for b in a + 1..4 {
                    out.insert((v[a].min(v[b]) as u32, v[a].max(v[b]) as u32), ());
                }
            }
        }
        out
    }

    /// Parts the pieces of edges that no element has; how many.
    ///
    /// Edges of two bodies, or of a body and the room, may lie on each other,
    /// each with points of its own. A piece is then parted at the point of the
    /// other one that lies on it: halved instead, it would never be free of
    /// that point, and the halves of both would part each other without end.
    fn split_pieces(&mut self, edges: &HashMap<(u32, u32), ()>) -> Result<usize, MeshError> {
        let mut number = HashMap::default();
        let mut fixed = Vec::new();
        for i in 0..self.nodes.len() {
            if self.nodes[i].fixed {
                number.insert(key(self.at(i)), i as u32);
                fixed.push(self.at(i));
            }
        }
        let tree = PointTree::new(&fixed);
        let mut added: Vec<DVec3> = Vec::new();
        let old = std::mem::take(&mut self.pieces);
        let mut count = 0;
        for (ends, piece) in old {
            let there = ends.map(|p| number.get(&key(p)).copied());
            let [Some(a), Some(b)] = there else { continue };
            if a == b || edges.contains_key(&(a.min(b), a.max(b))) {
                self.pieces.push((ends, piece));
                continue;
            }
            let (m, faces) = self.middle(&piece, (ends[0] + ends[1]) * 0.5);
            if let Some(q) = self.between(&piece, ends, m, &tree, &fixed) {
                self.pieces.push(([ends[0], q], piece));
                self.pieces.push(([q, ends[1]], piece));
                count += 1;
                continue;
            }
            if added.iter().any(|q| is_between(*q, ends)) {
                // Perhaps on this edge too: seen in the next round.
                self.pieces.push((ends, piece));
                count += 1;
                continue;
            }
            let near = SHORTEST * self.sizes.at(m);
            if m.distance(ends[0]).min(m.distance(ends[1])) <= near {
                self.notes.push(format!(
                    "an edge near ({:.3}, {:.3}, {:.3}) is not one of the mesh",
                    m.x, m.y, m.z
                ));
                continue;
            }
            let mut node = self.node(m, &faces);
            node.fixed = true;
            self.insert(m, node)?;
            added.push(m);
            self.pieces.push(([ends[0], m], piece));
            self.pieces.push(([m, ends[1]], piece));
            count += 1;
        }
        Ok(count)
    }

    /// Of the points there are on the edge of `piece` between `ends` the one
    /// nearest to its middle `m`.
    fn between(
        &self,
        piece: &Piece,
        ends: [DVec3; 2],
        m: DVec3,
        tree: &PointTree,
        fixed: &[DVec3],
    ) -> Option<DVec3> {
        let middle = (ends[0] + ends[1]) * 0.5;
        let near = tree.within(middle, 0.5 * ends[0].distance(ends[1]));
        let on = |q: &DVec3| {
            is_between(*q, ends) && self.middle(piece, *q).0.distance(*q) <= self.opts.touch
        };
        let found = near.into_iter().map(|i| fixed[i]).filter(on);
        found.min_by(|a, b| a.distance(m).total_cmp(&b.distance(m)))
    }

    /// The point of the edge of `piece` next to `p`, and its faces.
    fn middle(&self, piece: &Piece, p: DVec3) -> (DVec3, Vec<(u32, u32)>) {
        match self.shapes.get(piece.owner as usize) {
            Some(s) => {
                let faces = s.faces_of_edge(piece.edge as usize);
                let faces = faces.iter().map(|f| (piece.owner, *f as u32)).collect();
                (s.on_edge(piece.edge as usize, p), faces)
            }
            None => {
                let sides = sides_of_line(piece.edge);
                let faces = sides.iter().map(|s| (piece.owner, s.number())).collect();
                (self.room.onto(&sides, p), faces)
            }
        }
    }

    /// Where edges leave a body or the room without a point on its surface.
    /// In a body thinner than its elements no point is inside: there an edge
    /// goes from a point on one face through the body and out of another.
    fn crossings(&self, edges: &HashMap<(u32, u32), ()>) -> Vec<New> {
        let owners = self.shapes.len() as u32 + 1;
        let mut all: Vec<(u32, u32)> = edges.keys().copied().collect();
        all.sort_unstable();
        let mut out = Vec::new();
        for (a, b) in all {
            let [p, q] = [a, b].map(|v| &self.nodes[v as usize]);
            for owner in 0..owners {
                let k = owner as usize;
                let sides = [p.sides[k], q.sides[k]];
                if sides[0] == sides[1] {
                    continue;
                }
                let is_room = owner + 1 == owners;
                let beyond = |s: &[i8]| s.last().is_some_and(|s| *s > 0);
                if !is_room && (beyond(&p.sides) || beyond(&q.sides)) {
                    continue;
                }
                let ends = [self.at(a as usize), self.at(b as usize)];
                let Some((ends, first_inside)) = self.both_sides(owner, ends, sides) else {
                    continue;
                };
                out.push(New {
                    at: self.crossing(owner, ends, first_inside),
                    on: Some(owner),
                });
            }
        }
        out
    }

    /// The part of the line between `ends` that begins on one side of the
    /// surface of `owner` and ends on the other, and whether it begins inside;
    /// `sides` are those of `ends`, not both the same. `None` when the line
    /// from a point on the surface stays on the side of its other end.
    fn both_sides(
        &self,
        owner: u32,
        ends: [DVec3; 2],
        sides: [i8; 2],
    ) -> Option<([DVec3; 2], bool)> {
        let (on, off, side) = match sides {
            [0, side] => (ends[0], ends[1], side),
            [side, 0] => (ends[1], ends[0], side),
            [first, _] => return Some((ends, first < 0)),
        };
        // Lines between points of the room never leave it.
        self.shapes.get(owner as usize)?;
        let other = |p: &DVec3| self.signed(owner, *p) * f64::from(side) < 0.0;
        let from = ALONG.iter().map(|t| on.lerp(off, *t)).find(other)?;
        Some(([from, off], side > 0))
    }

    /// The place between `ends` on the surface of `owner`.
    fn crossing(&self, owner: u32, ends: [DVec3; 2], first_inside: bool) -> DVec3 {
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..12 {
            let m = 0.5 * (lo + hi);
            let d = self.signed(owner, ends[0].lerp(ends[1], m));
            if d == 0.0 {
                (lo, hi) = (m, m);
                break;
            }
            if (d < 0.0) == first_inside {
                lo = m;
            } else {
                hi = m;
            }
        }
        self.onto(owner, ends[0].lerp(ends[1], 0.5 * (lo + hi)))
    }

    /// Is the element inside the body or room `owner`?
    pub(super) fn is_in(&self, v: &[usize; 4], owner: u32) -> bool {
        let k = owner as usize;
        let sides = v.map(|v| self.nodes[v].sides[k]);
        if sides.iter().any(|s| *s > 0) {
            // With corners on both sides: where its middle is. Also with none inside when
            // those on the surface are on several faces, as at a point just beside an edge:
            // it goes through the body there. On one face it lies upon it, and where that
            // is round its middle can seem inside.
            let through = sides.iter().any(|s| *s < 0) || !self.on_one_face(v, owner);
            return through && self.signed(owner, self.centre(v)) < 0.0;
        }
        sides.iter().any(|s| *s < 0) || self.signed(owner, self.centre(v)) < 0.0
    }

    /// Do all corners on the surface of `owner` lie on one face of it?
    fn on_one_face(&self, v: &[usize; 4], owner: u32) -> bool {
        let on = |v: &&usize| self.nodes[**v].sides[owner as usize] == 0;
        let mut on = v.iter().filter(on).map(|v| &self.nodes[*v].faces);
        let Some(first) = on.next() else {
            return true;
        };
        let rest: Vec<_> = on.collect();
        (first.iter().filter(|f| f.0 == owner)).any(|f| rest.iter().all(|faces| faces.contains(f)))
    }

    pub(super) fn centre(&self, v: &[usize; 4]) -> DVec3 {
        v.iter().map(|v| self.at(*v)).sum::<DVec3>() * 0.25
    }

    /// Element faces on the skin of a body, or the outside of the room, whose
    /// corners are not on one face of it.
    fn dents(&self) -> Vec<New> {
        let room = self.shapes.len() as u32;
        let tets: Vec<Option<[usize; 4]>> = (0..self.dt.tets.len()).map(|t| self.tet(t)).collect();
        let in_room: Vec<bool> = tets
            .iter()
            .map(|v| v.as_ref().is_some_and(|v| self.is_in(v, room)))
            .collect();
        let mut out = Vec::new();
        for owner in (0..=room).rev() {
            let inside: Vec<bool> = (tets.iter().zip(&in_room))
                .map(|(v, r)| {
                    *r && (owner == room || v.as_ref().is_some_and(|v| self.is_in(v, owner)))
                })
                .collect();
            for t in (0..tets.len()).filter(|t| inside[*t]) {
                for k in 0..4 {
                    let beside = self.dt.tets[t].n[k] as usize;
                    if inside.get(beside).copied().unwrap_or(false) {
                        continue;
                    }
                    let f = self
                        .dt
                        .face(t as u32, k)
                        .map(|v| (v - crate::delaunay::SUPER) as usize);
                    if self.common_face(f, owner).is_none() {
                        let middle = (self.at(f[0]) + self.at(f[1]) + self.at(f[2])) / 3.0;
                        out.push(New {
                            at: self.onto(owner, middle),
                            on: Some(owner),
                        });
                    }
                }
            }
        }
        out
    }

    /// The face of `owner` all three nodes lie on.
    pub(super) fn common_face(&self, nodes: [usize; 3], owner: u32) -> Option<u32> {
        let [a, b, c] = nodes.map(|v| &self.nodes[v].faces);
        let both = |f: &&(u32, u32)| f.0 == owner && b.contains(f) && c.contains(f);
        a.iter().find(both).map(|f| f.1)
    }

    /// The middles of elements of the room without volume.
    fn flat(&self) -> Vec<New> {
        let mut out = Vec::new();
        for t in 0..self.dt.tets.len() {
            let Some(v) = self.tet(t) else { continue };
            if v.iter()
                .any(|v| self.nodes[*v].sides.last().is_some_and(|s| *s > 0))
            {
                continue;
            }
            let p = v.map(|v| self.at(v));
            let volume = (p[1] - p[0]).cross(p[2] - p[0]).dot(p[3] - p[0]).abs() / 6.0;
            let mut square = 0.0;
            for a in 0..4 {
                for b in a + 1..4 {
                    square += p[a].distance_squared(p[b]) / 6.0;
                }
            }
            if volume < FLAT * square.powf(1.5) {
                let on = (0..=self.shapes.len() as u32)
                    .find(|o| v.iter().all(|v| self.nodes[*v].sides[*o as usize] == 0));
                let middle = self.centre(&v);
                out.push(New {
                    at: on.map_or(middle, |o| self.onto(o, middle)),
                    on,
                });
            }
        }
        out
    }

    /// Adds those that keep their distance; how many.
    fn add(&mut self, new: Vec<New>) -> Result<usize, MeshError> {
        let places: Vec<DVec3> = new.iter().map(|n| n.at).collect();
        let kept = apart(&places, |p| GAP * self.sizes.at(p));
        let mut count = 0;
        for i in kept {
            let p = places[i];
            let near = NEAR * self.sizes.at(p);
            let Ok(t) = self.dt.locate(p, crate::delaunay::NONE) else {
                continue;
            };
            let corners = self.dt.tets[t as usize].v;
            if corners
                .iter()
                .any(|v| self.dt.pts[*v as usize].distance(p) < near)
            {
                continue;
            }
            let mut node = self.node(p, &[]);
            node.fixed = new[i].on.is_some();
            count += usize::from(self.insert(p, node)?);
        }
        Ok(count)
    }
}

/// Is `q` in the ball over the line between `ends`, and neither of them?
fn is_between(q: DVec3, ends: [DVec3; 2]) -> bool {
    (ends[0] - q).dot(ends[1] - q) < 0.0
}

/// A place as a key: the numbers as they are.
fn key(p: DVec3) -> [u64; 3] {
    p.to_array().map(f64::to_bits)
}
