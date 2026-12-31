// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skin of the two sides at the beginning: which edges belong together, the
//! same points on them, and the triangles of the first side copied onto the
//! second. Design: `docs/design/mesh-turned-sides.md`.

use super::{Turned, Twins};
use crate::divisions;
use crate::mesher::{Mesher, On};
use crate::HashMap;
use glam::DVec3;
use kangal_geom::brep::Solid;

/// Points this near, as a part of the element size, are in the same place.
const NEAR: f64 = 1e-5;

/// The points on every edge with their parameters.
type Samples = Vec<Vec<(DVec3, f64)>>;

impl Mesher<'_> {
    /// Finds what belongs together, and gives both sides the points of the side
    /// that has more of them. Nothing when no sides are asked for or they are no
    /// copies of each other.
    pub(crate) fn begin_twins(&mut self, samples: &mut Samples) {
        self.twins = None;
        let Some(turned) = &self.opts.turned else {
            return;
        };
        if !self.opts.layers.is_empty() {
            return self.say_parted("thin layers along faces are asked for");
        }
        let near = NEAR * self.opts.size;
        let twins = pair_edges(self.solid, turned, near);
        let Some(twins) = twins.filter(|t| self.share_points(t, samples, near)) else {
            return self.say_parted("a turn does not bring the one onto the other");
        };
        self.twins = Some(twins);
    }

    fn share_points(&self, twins: &Twins, samples: &mut Samples, near: f64) -> bool {
        let divided = |e: u32| divisions::of_edge(&self.opts.divisions, e as usize).is_some();
        let mut pairs: Vec<(u32, u32)> = twins.edges[0].iter().map(|(a, b)| (*a, *b)).collect();
        pairs.sort_unstable();
        for (a, b) in pairs.into_iter().filter(|(a, b)| a != b) {
            // A number of divisions asked for counts, else the finer edge.
            let weight = |e: u32| (divided(e), samples[e as usize].len());
            let (from, to, side) = match weight(b) > weight(a) {
                true => (b, a, 1),
                false => (a, b, 0),
            };
            let points = &samples[from as usize];
            let Some(own) = self.points_across(&twins.turned, points, to, side, near) else {
                return false;
            };
            samples[to as usize] = own;
        }
        true
    }

    /// `points` of an edge on side `side` as those of edge `to` on the other.
    fn points_across(
        &self,
        turned: &Turned,
        points: &[(DVec3, f64)],
        to: u32,
        side: usize,
        near: f64,
    ) -> Option<Vec<(DVec3, f64)>> {
        let edge = &self.solid.edges[to as usize];
        let ends = [(edge.start, edge.t0), (edge.end, edge.t1)];
        let [first, last] = ends.map(|(v, t)| (self.solid.vertices[v], t));
        let mut out = vec![first];
        for (p, _) in points.get(1..points.len().checked_sub(1)?)? {
            let q = turned.across(*p, side);
            let t = edge.curve.project_in(q, edge.t0, edge.t1);
            let own = edge.eval(t);
            if !(own.distance(q) <= near) {
                return None;
            }
            out.push((own, t));
        }
        out[1..].sort_by(|a, b| a.1.total_cmp(&b.1));
        out.push(last);
        out.windows(2).all(|w| w[0].1 < w[1].1).then_some(out)
    }

    /// Lays the triangles of the first side onto the second, which has none yet.
    /// `false`, and nothing done, when a point has no twin.
    pub(crate) fn copy_first_side(&mut self) -> bool {
        let Some(mut twins) = self.twins.take() else {
            return false;
        };
        let subs: Vec<([u32; 3], u32)> = (self.subs.iter())
            .filter(|s| s.alive)
            .filter_map(|s| Some((s.v, *twins.faces[0].get(&s.face)?)))
            .collect();
        if !self.pair_boundary(&mut twins, &subs) {
            self.say_parted("points at their edges do not meet");
            return false;
        }
        for (v, face) in subs {
            for v in v {
                if !twins.vertices[0].contains_key(&v) {
                    let p = twins.turned.across(self.pt(v), 0);
                    let p = self.project_face(face, p, self.opts.size);
                    let twin = self.new_vertex(p, On::Face(face));
                    twins.pair_vertices(0, v, twin);
                }
            }
            if let Some([a, b, c]) = twins.twins_of(0, v) {
                // Outwards is the other way there.
                self.add_sub([a, c, b], face);
            }
        }
        self.twins = Some(twins);
        true
    }

    /// Pairs the vertices of `subs` that lie on edges with those on the edges of
    /// the second side.
    fn pair_boundary(&self, twins: &mut Twins, subs: &[([u32; 3], u32)]) -> bool {
        let near = NEAR * self.opts.size;
        let second = self.segs.iter().filter(|s| s.alive);
        let second = second.filter(|s| twins.edges[1].contains_key(&s.edge));
        let mut there: Vec<(f64, u32)> = second
            .flat_map(|s| s.v)
            .map(|v| (self.pt(v).x, v))
            .collect();
        there.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        there.dedup();
        for v in subs.iter().flat_map(|s| s.0) {
            let inside = matches!(self.on[v as usize], On::Face(_));
            if inside || twins.vertices[0].contains_key(&v) {
                continue;
            }
            let p = twins.turned.across(self.pt(v), 0);
            let from = there.partition_point(|q| q.0 < p.x - near);
            let within = there[from..].iter().take_while(|q| q.0 <= p.x + near);
            let nearest = within
                .map(|q| (self.pt(q.1).distance(p), q.1))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            match nearest.filter(|q| q.0 <= near) {
                Some((_, twin)) => twins.pair_vertices(0, v, twin),
                None => return false,
            }
        }
        true
    }
}

/// The faces and edges of the two sides that belong together; `None` when an
/// edge has no partner.
fn pair_edges(solid: &Solid, turned: &Turned, near: f64) -> Option<Twins> {
    let mut out = Twins {
        turned: turned.clone(),
        faces: [HashMap::default(), HashMap::default()],
        edges: [HashMap::default(), HashMap::default()],
        vertices: [HashMap::default(), HashMap::default()],
    };
    for &[first, second] in &turned.faces {
        let of = |f: usize| -> Option<Vec<usize>> {
            let uses = solid.faces.get(f)?.loops.iter().flatten();
            let mut all: Vec<usize> = uses.map(|u| u.edge).collect();
            all.sort_unstable();
            all.dedup();
            Some(all)
        };
        let (own, others) = (of(first)?, of(second)?);
        if first == second || own.len() != others.len() {
            return None;
        }
        for e in own {
            let partner = others
                .iter()
                .find(|o| is_copy([solid; 2], turned, e, **o, near))?;
            out.edges[0].insert(e as u32, *partner as u32);
            out.edges[1].insert(*partner as u32, e as u32);
        }
        out.faces[0].insert(first as u32, second as u32);
        out.faces[1].insert(second as u32, first as u32);
    }
    let whole = |m: &[HashMap<u32, u32>; 2]| m[0].len() == m[1].len();
    (!turned.faces.is_empty() && whole(&out.faces) && whole(&out.edges)).then_some(out)
}

/// Does the turn bring edge `a` of the first solid onto edge `b` of the second, whichever
/// way they run?
pub(crate) fn is_copy(
    [first, second]: [&Solid; 2],
    turned: &Turned,
    a: usize,
    b: usize,
    near: f64,
) -> bool {
    let (from, to) = (&first.edges[a], &second.edges[b]);
    let meet = |p: DVec3, q: DVec3| p.distance(q) <= near;
    let own = [from.start, from.end].map(|v| turned.across(first.vertices[v], 0));
    let there = [to.start, to.end].map(|v| second.vertices[v]);
    let along = meet(own[0], there[0]) && meet(own[1], there[1]);
    let against = meet(own[0], there[1]) && meet(own[1], there[0]);
    (along || against)
        && [0.25, 0.5, 0.75].into_iter().all(|part| {
            let p = turned.across(from.eval(from.t0 + part * (from.t1 - from.t0)), 0);
            meet(to.eval(to.curve.project_in(p, to.t0, to.t1)), p)
        })
}
