// SPDX-License-Identifier: AGPL-3.0-or-later
//! Details smaller than a given length are left out of a mesh. The first
//! skin holds every edge and face of the part, however small; its edges
//! shorter than the length are drawn together into one of their ends, so a
//! tiny chamfer becomes a sharp edge and a sliver of a face a line.
//!
//! An edge is only drawn together where the skin stays a closed surface
//! (its ends have no neighbours in common but the two across from it; Dey
//! et al. 1999, "Topology preserving edge contraction") and no triangle
//! beside it turns over. The skin moves by no more than about the length.
//! The part itself does not change: whatever is meshed later still lies on
//! its exact curves and surfaces.
//!
//! Where faces are joined for the mesh ([`crate::joined`]) the length is another
//! one at every place, and what carries a condition stays.
//!
//! Design: `docs/design/mesh-sizing.md`, "Small details".

use crate::joined::{Draw, Limits};
use crate::mesher::{Mesher, On};
use crate::skin::{ekey, Sub};
use crate::{HashMap, MeshError};
use glam::DVec3;
use kangal_geom::brep::Edge;

/// The triangles around each vertex.
type Fans = HashMap<u32, Vec<u32>>;

/// A skin edge to draw together: its length, its ends and, where faces are joined,
/// how.
type Short = (f64, (u32, u32), Option<Draw>);

/// Most rounds over all short edges; each round starts from what the one
/// before left.
const ROUNDS: usize = 8;
/// A triangle beside a drawn-together edge may turn by this (cosine).
const TURN: f64 = 0.5;
/// It keeps at least this area over the square of its longest side.
const WIDTH: f64 = 1e-3;

impl Mesher<'_> {
    /// Leaves out what is smaller than the length asked for, or than the
    /// part `small` of an element there.
    pub(crate) fn leave_out_small(&mut self, small: f64) -> Result<(), MeshError> {
        let length = self.opts.leave_out.unwrap_or(0.0);
        let limits = Limits::of(self);
        let limits = limits.as_ref();
        if length.max(small) <= 0.0 && limits.is_none() {
            return Ok(());
        }
        let skin = self.keep_skin();
        // The first triangles of a strip are a fan from one corner: its sides see
        // each other only once every face is Delaunay.
        let mut all: Vec<(u32, u32)> = self.edges.keys().copied().collect();
        all.sort_unstable();
        all.into_iter().for_each(|e| self.legalize(vec![e]));
        let mut before = vec![false; self.solid.faces.len()];
        self.mark_faces(&mut before);
        for _ in 0..ROUNDS {
            self.opts.check_stop()?;
            self.face_across(length, small, limits);
            let mut fans = self.fans();
            let short = self.short_ones(length, small, limits);
            let mut done = false;
            for (_, (a, b), draw) in short {
                done |= self.draw_together(a, b, limits.zip(draw), &mut fans);
            }
            if !done {
                break;
            }
        }
        self.recent.clear();
        // A mesh that failed (`small`) is to be another one all the same.
        if !self.drawn && small <= 0.0 {
            self.back_to(skin);
            return Ok(());
        }
        self.settle();
        self.say_what_is_gone(&before);
        self.check_closed()
    }

    /// The skin edges to draw together, the shortest first.
    fn short_ones(&self, length: f64, small: f64, limits: Option<&Limits>) -> Vec<Short> {
        let of = |&(a, b): &(u32, u32)| {
            let l = self.pt(a).distance(self.pt(b));
            let middle = 0.5 * (self.pt(a) + self.pt(b));
            let usual = self.negligible(middle, length, small);
            match limits {
                None => (l < usual).then_some((l, (a, b), None)),
                Some(x) => Some((l, (a, b), Some(x.between(self, (a, b), usual)?))),
            }
        };
        let mut short: Vec<Short> = self.edges.keys().filter_map(of).collect();
        short.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        short
    }

    /// The length below which a detail at `p` is left out.
    fn negligible(&self, p: DVec3, length: f64, small: f64) -> f64 {
        match small > 0.0 {
            true => length.max(small * self.size.at(p)),
            false => length,
        }
    }

    /// Along a thin strip the points of its two sides need not lie across
    /// from each other: gives the side across from a point one there, so
    /// that the strip can be drawn together.
    fn face_across(&mut self, length: f64, small: f64, limits: Option<&Limits>) {
        let mut thin: Vec<(f64, u32, (u32, u32))> = Vec::new();
        for sub in self.subs.iter().filter(|s| s.alive) {
            for i in 0..3 {
                let (v, a, b) = (sub.v[i], sub.v[(i + 1) % 3], sub.v[(i + 2) % 3]);
                let least = self.negligible(self.pt(v), length, small);
                if let Some(limits) = limits {
                    if let Some(high) = self.height_joined(sub.face, [v, a, b], least, limits) {
                        thin.push((high, v, ekey(a, b)));
                    }
                    continue;
                }
                if !self.is_across(v, a, b) {
                    continue;
                }
                if let Some(high) = self.height_between(v, a, b).filter(|h| *h < least) {
                    thin.push((high, v, ekey(a, b)));
                }
            }
        }
        thin.sort_by(|x, y| x.0.total_cmp(&y.0).then((x.1, x.2).cmp(&(y.1, y.2))));
        for (_, v, (a, b)) in thin {
            let mut beside = self.subs_of_edge(a, b).into_iter();
            // It may be gone by an earlier split.
            if let Some(s) = beside.find(|s| self.subs[*s as usize].v.contains(&v)) {
                self.split_across(v, a, b, self.subs[s as usize].face);
            }
        }
    }

    /// The height of `v` over `(a, b)` on `face`, where that is to be drawn together
    /// because of what is joined. `least`: the length of small details there.
    fn height_joined(
        &self,
        face: u32,
        [v, a, b]: [u32; 3],
        least: f64,
        limits: &Limits,
    ) -> Option<f64> {
        let high = self.height_between(v, a, b)?;
        let (p, q) = (self.pt(a), self.pt(b));
        let along = q - p;
        let foot = p + along * ((self.pt(v) - p).dot(along) / along.length_squared());
        // Of small details the usual search tells what lies across.
        let across = self.is_across(v, a, b);
        let to = |w: u32| {
            let at = [self.pt(v), foot];
            let draw = limits.over_face(self, face, [v, w], at, least)?;
            (draw.is_joining() || across).then_some(draw)
        };
        let draw = to(a).or_else(|| to(b))?;
        // The sides already have points close enough to each other.
        let nearest = self.pt(v).distance(p).min(self.pt(v).distance(q));
        if draw.is_joining() && nearest < draw.limit {
            return None;
        }
        (high < draw.limit).then_some(high)
    }

    /// Do two corners of the triangle lie on edges of the part that do not
    /// meet, as the long sides of a strip? Three points of one arc, or of an
    /// arc that runs into a line, make flat triangles too, but no detail.
    fn is_across(&self, v: u32, a: u32, b: u32) -> bool {
        let ends = |e: u32| {
            let e = &self.solid.edges[e as usize];
            [e.start, e.end]
        };
        let meet = |e: u32, f: u32| e == f || ends(e).iter().any(|c| ends(f).contains(c));
        let on = [v, a, b].map(|x| self.edges_at(x));
        let apart = |x: &[u32], y: &[u32]| {
            let some = !x.is_empty() && !y.is_empty();
            some && !x.iter().any(|e| y.iter().any(|f| meet(*e, *f)))
        };
        apart(&on[0], &on[1]) || apart(&on[1], &on[2]) || apart(&on[2], &on[0])
    }

    /// The edges of the part vertex `v` lies on.
    fn edges_at(&self, v: u32) -> Vec<u32> {
        match self.on[v as usize] {
            On::Edge(e) => vec![e],
            On::Vertex(c) => {
                let all = self.solid.edges.iter().enumerate();
                let at = |e: &Edge| [e.start, e.end].contains(&(c as usize));
                all.filter(|(_, e)| at(e)).map(|(i, _)| i as u32).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The height of `v` over edge `(a, b)` when its foot is well between
    /// the ends.
    fn height_between(&self, v: u32, a: u32, b: u32) -> Option<f64> {
        let (p, a, b) = (self.pt(v), self.pt(a), self.pt(b));
        let along = b - a;
        let t = (p - a).dot(along) / along.length_squared();
        let high = p.distance(a + along * t);
        let room = (t.min(1.0 - t)) * along.length();
        (room > high).then_some(high)
    }

    /// Splits edge `(a, b)` at the place closest to `v`.
    fn split_across(&mut self, v: u32, a: u32, b: u32, face: u32) {
        let p = self.pt(v);
        if let Some(&s) = self.seg_key.get(&ekey(a, b)) {
            let seg = self.segs[s as usize];
            let (lo, hi) = (seg.t[0].min(seg.t[1]), seg.t[0].max(seg.t[1]));
            let curve = &self.solid.edges[seg.edge as usize].curve;
            let t = curve.project_in(p, lo, hi);
            if !seg.fixed && lo < t && t < hi {
                self.split_segment_at(s, t);
            }
            return;
        }
        let (pa, along) = (self.pt(a), self.pt(b) - self.pt(a));
        let foot = pa + along * ((p - pa).dot(along) / along.length_squared());
        let share = (foot - pa).length() / along.length();
        let [off_a, off_b] = self.off_face(face, [a, b]);
        let new = self.project_face(face, foot, 0.5 * along.length());
        let new = new + off_a * (1.0 - share) + off_b * share;
        let new = self.new_vertex(new, On::Face(face));
        self.split_with(a, b, new);
    }

    /// The skin triangles around every vertex.
    fn fans(&self) -> Fans {
        let mut fans = Fans::default();
        for (s, sub) in self.subs.iter().enumerate().filter(|(_, s)| s.alive) {
            for v in sub.v {
                fans.entry(v).or_default().push(s as u32);
            }
        }
        fans
    }

    fn mark_faces(&self, seen: &mut [bool]) {
        for s in self.subs.iter().filter(|s| s.alive) {
            seen[s.face as usize] = true;
        }
    }

    fn say_what_is_gone(&mut self, before: &[bool]) {
        let mut now = vec![false; before.len()];
        self.mark_faces(&mut now);
        self.gone = (0..now.len()).filter(|f| before[*f] && !now[*f]).collect();
        let names: Vec<String> = (self.gone.iter())
            .map(|f| self.opts.face_name(*f))
            .collect();
        if let Some(first) = names.first() {
            self.notes.push(format!(
                "{} small faces are left out of the mesh, the first is {first}",
                names.len()
            ));
        }
    }

    /// What holds a vertex most firmly stays where it is.
    fn rank(&self, v: u32) -> u8 {
        match self.on[v as usize] {
            On::Vertex(_) => 2,
            On::Edge(_) => 1,
            _ => 0,
        }
    }

    /// Draws skin edge `(a, b)` together into its firmer end.
    fn draw_together(
        &mut self,
        a: u32,
        b: u32,
        joined: Option<(&Limits, Draw)>,
        fans: &mut Fans,
    ) -> bool {
        if !self.edges.contains_key(&ekey(a, b)) {
            return false;
        }
        let fixed = self.seg_key.get(&ekey(a, b));
        if fixed.is_some_and(|s| self.segs[*s as usize].fixed) {
            return false;
        }
        let orders = match self.rank(a).cmp(&self.rank(b)) {
            std::cmp::Ordering::Greater => vec![(a, b)],
            std::cmp::Ordering::Less => vec![(b, a)],
            std::cmp::Ordering::Equal => vec![(a, b), (b, a)],
        };
        let turn = joined.and_then(|(_, d)| d.turn).unwrap_or(TURN);
        let into = orders.into_iter().find(|&(stays, goes)| {
            joined.is_none_or(|(l, d)| l.may_move(self, stays, goes, &d))
                && self.may_go(stays, goes, turn, fans)
        });
        let Some((stays, goes)) = into else {
            return false;
        };
        self.replace_vertex(stays, goes, fans);
        self.drawn = true;
        true
    }

    fn neighbours(&self, v: u32, fans: &Fans) -> Vec<u32> {
        let fan = fans.get(&v).into_iter().flatten();
        let mut out: Vec<u32> = fan.flat_map(|s| self.subs[*s as usize].v).collect();
        out.sort_unstable();
        out.dedup();
        out.retain(|x| *x != v);
        out
    }

    /// Does the skin stay whole and the right way round when `goes` moves
    /// into `stays`, no triangle beside it turning by more than `turn`?
    fn may_go(&self, stays: u32, goes: u32, turn: f64, fans: &Fans) -> bool {
        let beside = self.neighbours(stays, fans);
        let common = self.neighbours(goes, fans);
        let common = common.iter().filter(|v| beside.contains(v)).count();
        if common != 2 || self.subs_of_edge(stays, goes).len() != 2 {
            return false;
        }
        let to = self.pt(stays);
        fans.get(&goes).into_iter().flatten().all(|s| {
            let v = self.subs[*s as usize].v;
            if v.contains(&stays) {
                return true;
            }
            let was = v.map(|x| self.pt(x));
            let is = v.map(|x| if x == goes { to } else { self.pt(x) });
            let (m, n) = (square_to(&was), square_to(&is));
            let long = (0..3).map(|i| is[i].distance_squared(is[(i + 1) % 3]));
            let wide = n.length() > WIDTH * long.fold(0.0, f64::max);
            // A needle has no direction to keep.
            wide && (m.length() == 0.0 || m.dot(n) > turn * m.length() * n.length())
        })
    }

    fn replace_vertex(&mut self, stays: u32, goes: u32, fans: &mut Fans) {
        // Along one edge of the part the next piece begins where `stays` is.
        let between = self.seg_key.get(&ekey(goes, stays)).map(|s| {
            let seg = self.segs[*s as usize];
            (seg.edge, seg.t[usize::from(seg.v[1] == stays)])
        });
        for x in self.neighbours(goes, fans) {
            let Some(s) = self.seg_key.remove(&ekey(goes, x)) else {
                continue;
            };
            // Two edges with nothing left between them are one.
            if x == stays || self.seg_key.contains_key(&ekey(stays, x)) {
                self.segs[s as usize].alive = false;
                continue;
            }
            let seg = &mut self.segs[s as usize];
            let end = usize::from(seg.v[1] == goes);
            seg.v[end] = stays;
            if let Some((_, t)) = between.filter(|(e, _)| *e == seg.edge) {
                seg.t[end] = t;
            }
            self.seg_key.insert(ekey(stays, x), s);
        }
        let ids = fans.remove(&goes).unwrap_or_default();
        let old: Vec<Sub> = ids.iter().map(|s| self.subs[*s as usize]).collect();
        // All go before a new one comes: an edge has room for two.
        for (&s, sub) in ids.iter().zip(&old) {
            self.remove_sub(s);
            for v in sub.v {
                if let Some(fan) = fans.get_mut(&v) {
                    fan.retain(|x| *x != s);
                }
            }
        }
        for sub in old.iter().filter(|s| !s.v.contains(&stays)) {
            let v = sub.v.map(|x| if x == goes { stays } else { x });
            let new = self.add_sub(v, sub.face);
            for x in v {
                fans.entry(x).or_default().push(new);
            }
        }
    }

    /// Says anew what each vertex lies on, from the edges and faces that are
    /// left around it.
    fn settle(&mut self) {
        let fans = self.fans();
        let mut edges: HashMap<u32, Vec<u32>> = HashMap::default();
        for s in self.segs.iter().filter(|s| s.alive) {
            for v in s.v {
                edges.entry(v).or_default().push(s.edge);
            }
        }
        for (&v, fan) in &fans {
            let around = edges.get(&v).map_or(&[][..], Vec::as_slice);
            let now = self.on[v as usize];
            self.on[v as usize] = match (now, around) {
                (On::Vertex(_), [_, ..]) => now,
                (_, []) => On::Face(self.subs[fan[0] as usize].face),
                (_, [a, b]) if a == b => On::Edge(*a),
                (_, [a, ..]) => On::Vertex(self.solid.edges[*a as usize].start as u32),
            };
        }
        // Vertices with nothing around them are not part of the skin.
        self.left_out = (0..self.dt.pts.len() as u32)
            .filter(|v| self.on[*v as usize] != On::Super && !fans.contains_key(v))
            .collect();
    }
}

/// Twice the area of a triangle, along its normal.
fn square_to(p: &[DVec3; 3]) -> DVec3 {
    (p[1] - p[0]).cross(p[2] - p[0])
}
