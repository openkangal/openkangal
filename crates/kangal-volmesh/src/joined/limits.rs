// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which skin edges are drawn together because something is joined there, how
//! long they may be, and what may move. A limit is a part of the element size at
//! the place, or a length given for it.
//!
//! By the rule a sliver goes where the surface runs on smoothly over at least one
//! of its long sides and does not bend across it: a fillet stays a fillet. An end
//! where two sides of a face come together at a small angle is pinched whatever the
//! face is; that is how a fillet runs out.
//!
//! Design: `docs/design/mesh-joined-faces.md`.

use crate::divisions;
use crate::mesher::{Mesher, On};
use crate::skin::ekey;
use crate::HashMap;
use glam::DVec3;
use kangal_geom::brep::Edge;
use std::cell::RefCell;

/// Of an element: what is joined by hand,
const HAND: f64 = 1.0;
/// a sliver between smooth neighbours, a short edge and a thin end by the rule.
const SLIVER: f64 = 0.5;
const SHORT: f64 = 0.3;
const THIN_END: f64 = 0.25;
/// Two faces go on smoothly within this angle (cosine of 10 degrees).
const SMOOTH: f64 = 0.985;
/// A sliver bends less than this across itself, and by the rule no triangle beside
/// it turns more (cosine of 20 degrees).
const TURN_BY_RULE: f64 = 0.94;
/// So far a face joined by hand may bend from side to side (cosine): a quarter of a
/// circle and a little more.
const TURN_ACROSS: f64 = -0.2;
/// Two sides that come together form a thin end below this angle (cosine of 15
/// degrees); of a face joined by hand below 30.
const THIN: f64 = 0.966;
const THIN_BY_HAND: f64 = 0.866;
/// The sides of a strip are at least so many times as long as its end, and run so
/// far side by side (cosine).
const STRIP: f64 = 2.0;
const SIDE_BY_SIDE: f64 = 0.8;
/// Off the faces an edge of an import lies by its gap: what is shorter than so many
/// gaps means nothing.
const GAPS: f64 = 2.0;
/// Places along an edge where its two faces are compared.
const LOOKS: usize = 5;

/// The length of an edge.
pub(super) fn length(e: &Edge) -> f64 {
    let at = |i: usize| e.eval(e.t0 + (e.t1 - e.t0) * i as f64 / 32.0);
    (0..32).map(|i| at(i).distance(at(i + 1))).sum()
}

/// How two points at the rim of a face lie to each other.
#[derive(Clone, Copy)]
enum Across {
    /// On sides that do not meet.
    Apart,
    /// On sides that meet at a corner, with the cosine of the angle there.
    End(f64),
}

/// How a skin edge is drawn together.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Draw {
    /// What is shorter goes.
    pub limit: f64,
    /// Triangles beside it may turn by this (cosine); `None`: by the usual one.
    pub turn: Option<f64>,
    /// The face that goes: only what is joined over its sides moves; `None`: any
    /// vertex off an edge that is not kept.
    joins: Option<u32>,
}

impl Draw {
    /// Because faces are joined there, not because the detail is small.
    pub fn is_joining(&self) -> bool {
        self.joins.is_some() || self.turn.is_some()
    }
}

/// The conditions on the two sides of an edge.
type Rim = [Vec<usize>; 2];

/// What is joined, ready for the skin.
pub(crate) struct Limits {
    by_rule: bool,
    /// By face: joined by hand; the length given for it.
    hand: Vec<bool>,
    faces: Vec<Option<f64>>,
    edges: Vec<Option<f64>>,
    /// By edge: joined by hand, or between two faces that are.
    freed: Vec<bool>,
    /// Its points are given, or every detail beside it stays.
    kept: Vec<bool>,
    /// What the faces beside it carry, when that is not the same: the rim of a load.
    rims: Vec<Option<Rim>>,
    lengths: Vec<f64>,
    sides: Vec<Vec<usize>>,
    /// The edges at each corner of the part.
    corners: HashMap<u32, Vec<u32>>,
    smooth: RefCell<HashMap<u32, bool>>,
}

impl Limits {
    /// `None` when nothing is joined: then a mesh is made as if there were no such
    /// thing.
    pub fn of(m: &Mesher) -> Option<Limits> {
        let (solid, joined) = (m.solid, &m.opts.joined);
        let gaps = solid.edges.iter().any(|e| e.gap > 0.0);
        if !joined.is_set() && !gaps {
            return None;
        }
        let lengths: Vec<f64> = solid.edges.iter().map(length).collect();
        let short = |(e, l): (&Edge, &f64)| *l < GAPS * e.gap;
        if !joined.is_set() && !solid.edges.iter().zip(&lengths).any(short) {
            return None;
        }
        let mut hand = vec![false; solid.faces.len()];
        joined.faces.iter().flatten().for_each(|f| hand[*f] = true);
        let mut faces = vec![None; solid.faces.len()];
        let mut edges = vec![None; solid.edges.len()];
        for l in &joined.lengths {
            l.faces.iter().for_each(|f| faces[*f] = Some(l.length));
            l.edges.iter().for_each(|e| edges[*e] = Some(l.length));
        }
        // Two sides that are to be alike would no longer be.
        let turned = m.opts.turned.iter().flat_map(|t| t.faces.iter().flatten());
        turned.for_each(|f| faces[*f] = Some(0.0));
        let mut sides = vec![Vec::new(); solid.edges.len()];
        for (f, face) in solid.faces.iter().enumerate() {
            face.loops
                .iter()
                .flatten()
                .for_each(|c| sides[c.edge].push(f));
        }
        // Thin layers are one more condition.
        let layers = |f: usize| m.opts.layers.iter().any(|l| l.faces.contains(&f));
        let carries = |f: usize| -> Vec<usize> {
            let layered = layers(f).then_some(usize::MAX);
            joined.on(f).chain(layered).collect()
        };
        let mut rims = vec![None; solid.edges.len()];
        let mut freed = vec![false; solid.edges.len()];
        joined.edges.iter().for_each(|e| freed[*e] = true);
        let mut kept = vec![false; solid.edges.len()];
        for (e, sides) in sides.iter().enumerate() {
            kept[e] = divisions::of_edge(&m.opts.divisions, e).is_some()
                || edges[e] == Some(0.0)
                || sides.iter().any(|f| faces[*f] == Some(0.0));
            if let [f, g] = sides[..] {
                let mut rim = [carries(f), carries(g)];
                rim.sort_unstable();
                rims[e] = (rim[0] != rim[1]).then_some(rim);
            }
            let together = |group: &Vec<usize>| match group[..] {
                [alone] => sides.contains(&alone),
                _ => sides.len() == 2 && sides.iter().all(|f| group.contains(f)),
            };
            freed[e] |= joined.faces.iter().any(together);
            // Of the faces beside it the one that keeps most.
            if edges[e].is_none() {
                let own = sides.iter().filter_map(|f| faces[*f]);
                edges[e] = own.min_by(f64::total_cmp);
            }
        }
        let mut corners: HashMap<u32, Vec<u32>> = HashMap::default();
        for (i, e) in solid.edges.iter().enumerate() {
            corners.entry(e.start as u32).or_default().push(i as u32);
            if !e.is_closed() {
                corners.entry(e.end as u32).or_default().push(i as u32);
            }
        }
        Some(Limits {
            by_rule: joined.by_rule,
            hand,
            faces,
            edges,
            freed,
            kept,
            rims,
            lengths,
            sides,
            corners,
            smooth: RefCell::default(),
        })
    }

    /// The edges of the part vertex `v` lies on.
    fn at(&self, m: &Mesher, v: u32) -> Vec<u32> {
        match m.on[v as usize] {
            On::Edge(e) => vec![e],
            On::Vertex(c) => self.corners.get(&c).cloned().unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// How `a` and `b`, which see each other over a face, lie at its rim; `None` on
    /// one edge, and inside the face.
    fn across(&self, m: &Mesher, [a, b]: [u32; 2], at: [DVec3; 2]) -> Option<Across> {
        let (on_a, on_b) = (self.at(m, a), self.at(m, b));
        if on_a.is_empty() || on_b.is_empty() || on_a.iter().any(|e| on_b.contains(e)) {
            return None;
        }
        let ends = |e: &u32| {
            let e = &m.solid.edges[*e as usize];
            [e.start, e.end]
        };
        let mut narrowest = None;
        for c in on_a.iter().flat_map(ends) {
            if !on_b.iter().any(|e| ends(e).contains(&c)) {
                continue;
            }
            let c = m.solid.vertices[c];
            let [p, q] = at.map(|p| (p - c).normalize_or_zero());
            let cos = p.dot(q);
            narrowest = Some(narrowest.map_or(cos, |n: f64| n.min(cos)));
        }
        Some(narrowest.map_or(Across::Apart, Across::End))
    }

    /// Do the faces beside edge `e` go on smoothly over it?
    fn is_smooth(&self, m: &Mesher, e: u32) -> bool {
        if let Some(known) = self.smooth.borrow().get(&e) {
            return *known;
        }
        let edge = &m.solid.edges[e as usize];
        let smooth = match self.sides[e as usize][..] {
            [f, g] => (1..=LOOKS).all(|i| {
                let share = i as f64 / (LOOKS + 1) as f64;
                let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * share);
                let [n, k] = [f, g].map(|f| m.face_normal(f as u32, p));
                n.is_finite() && k.is_finite() && n.dot(k) > SMOOTH
            }),
            // A seam.
            _ => edge.seam,
        };
        self.smooth.borrow_mut().insert(e, smooth);
        smooth
    }

    /// The cosine between the normals of face `f` at two points of it.
    fn bend(m: &Mesher, f: usize, at: [DVec3; 2]) -> f64 {
        let [n, k] = at.map(|p| m.face_normal(f as u32, p));
        match n.is_finite() && k.is_finite() {
            true => n.dot(k),
            // At a tip there is no normal; nothing bends there either.
            false => 1.0,
        }
    }

    /// Across face `f`, between `v` at its rim and `w`, or a place on the other side
    /// near `w`, both given by `at`: `long` apart. `usual` is the limit of small
    /// details there.
    pub fn over_face(
        &self,
        m: &Mesher,
        f: u32,
        ends: [u32; 2],
        at: [DVec3; 2],
        usual: f64,
    ) -> Option<Draw> {
        let f = f as usize;
        let any = |limit| Draw {
            limit,
            turn: None,
            joins: None,
        };
        if let Some(own) = self.faces[f] {
            return (own > 0.0).then(|| any(own));
        }
        let long = at[0].distance(at[1]);
        if long < usual {
            return Some(any(usual));
        }
        if !self.hand[f] && !self.by_rule {
            return None;
        }
        let h = m.size.at((at[0] + at[1]) * 0.5);
        if long >= HAND * h {
            return None;
        }
        let across = self.across(m, ends, at)?;
        if self.hand[f] {
            let there = match across {
                Across::Apart => Self::bend(m, f, at) > TURN_ACROSS,
                Across::End(cos) => cos > THIN_BY_HAND,
            };
            if there {
                return Some(Draw {
                    limit: HAND * h,
                    turn: None,
                    joins: Some(f as u32),
                });
            }
        }
        if !self.by_rule {
            return None;
        }
        let pinched = match across {
            Across::Apart => false,
            Across::End(cos) if cos > THIN => long < THIN_END * h,
            Across::End(_) => return None,
        };
        let sliver = || long < SLIVER * h && Self::bend(m, f, at) > TURN_BY_RULE;
        (pinched || sliver()).then_some(Draw {
            limit: if pinched { THIN_END } else { SLIVER } * h,
            turn: Some(TURN_BY_RULE),
            joins: (!pinched).then_some(f as u32),
        })
    }

    /// Along a piece `long` of edge `e` of the part, around `middle`.
    pub fn along(&self, m: &Mesher, e: u32, long: f64, middle: DVec3, usual: f64) -> Option<Draw> {
        let e = e as usize;
        let any = |limit| Draw {
            limit,
            turn: None,
            joins: None,
        };
        if let Some(own) = self.edges[e] {
            return (own > 0.0).then(|| any(own));
        }
        let usual = usual.max(GAPS * m.solid.edges[e].gap);
        if long < usual {
            return Some(any(usual));
        }
        let h = m.size.at(middle);
        let whole = self.lengths[e];
        let of_joined = self.sides[e].iter().any(|f| self.hand[*f]);
        if (self.freed[e] || of_joined) && whole < HAND * h {
            return Some(any(HAND * h));
        }
        if !self.by_rule || whole >= SLIVER * h {
            return None;
        }
        let share = match self.ends_strip(m, e) {
            Some(true) => SLIVER,
            None if whole < SHORT * h => SHORT,
            _ => return None,
        };
        Some(Draw {
            limit: share * h,
            turn: Some(TURN_BY_RULE),
            joins: None,
        })
    }

    /// Is edge `e` the narrow end of a strip, whose sides run on from it side by
    /// side? `Some(true)`: of slivers only, which go on smoothly over a side; a strip
    /// that does not, such as a chamfer, keeps its ends.
    fn ends_strip(&self, m: &Mesher, e: usize) -> Option<bool> {
        let of = |f: &usize| {
            let mut loops = m.solid.faces[*f].loops.iter();
            let own = loops.find(|l| l.iter().any(|c| c.edge == e))?;
            let n = own.len();
            let i = own.iter().position(|c| c.edge == e)?;
            let beside = [own[(i + n - 1) % n].edge, own[(i + 1) % n].edge];
            if n < 3
                || beside
                    .iter()
                    .any(|b| self.lengths[*b] < STRIP * self.lengths[e])
            {
                return None;
            }
            let edge = &m.solid.edges[e];
            let away = |b: usize| {
                let own = &m.solid.edges[b];
                let c = match [own.start, own.end].contains(&edge.start) {
                    true => edge.start,
                    false => edge.end,
                };
                Self::leaves(m, b as u32, c as u32)
            };
            if away(beside[0]).dot(away(beside[1])) < SIDE_BY_SIDE {
                return None;
            }
            let at = [edge.eval(edge.t0), edge.eval(edge.t1)];
            let smooth = beside.iter().any(|b| self.is_smooth(m, *b as u32));
            Some(smooth && Self::bend(m, *f, at) > TURN_BY_RULE)
        };
        self.sides[e].iter().filter_map(of).reduce(|a, b| a && b)
    }

    /// How the skin edge `(a, b)` is drawn together; `None`: it stays.
    pub fn between(&self, m: &Mesher, (a, b): (u32, u32), usual: f64) -> Option<Draw> {
        let at = [m.pt(a), m.pt(b)];
        let long = at[0].distance(at[1]);
        let draw = match m.seg_key.get(&ekey(a, b)) {
            Some(s) => {
                let e = m.segs[*s as usize].edge;
                self.along(m, e, long, (at[0] + at[1]) * 0.5, usual)
            }
            None => {
                let s = *m.subs_of_edge(a, b).first()?;
                self.over_face(m, m.subs[s as usize].face, [a, b], at, usual)
            }
        };
        draw.filter(|d| long < d.limit)
    }

    /// The way edge `e` leaves the corner `c`.
    fn leaves(m: &Mesher, e: u32, c: u32) -> DVec3 {
        let edge = &m.solid.edges[e as usize];
        let share = if edge.start == c as usize { 0.1 } else { 0.9 };
        let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * share);
        (p - m.solid.vertices[c as usize]).normalize_or_zero()
    }

    /// Does the rim of a load run straight through `goes`, over the edge that leads to
    /// `to`? Then the vertex may slide along it: the area below the load stays.
    fn slides_on_rim(&self, m: &Mesher, goes: u32, from: &[u32], to: &[u32]) -> bool {
        let On::Vertex(c) = m.on[goes as usize] else {
            return false;
        };
        let rim = |e: u32| self.rims[e as usize].as_ref();
        let own: Vec<u32> = from.iter().copied().filter(|e| rim(*e).is_some()).collect();
        let [e, f] = own[..] else { return false };
        let straight = Self::leaves(m, e, c).dot(Self::leaves(m, f, c)) < -SMOOTH;
        rim(e) == rim(f) && straight && (to.contains(&e) || to.contains(&f))
    }

    /// May `goes` move into `stays`? Off an edge that is kept nothing moves; along
    /// it, it may.
    pub fn may_move(&self, m: &Mesher, stays: u32, goes: u32, draw: &Draw) -> bool {
        let (from, to) = (self.at(m, goes), self.at(m, stays));
        let left: Vec<u32> = (from.iter().copied()).filter(|e| !to.contains(e)).collect();
        if left.iter().any(|e| self.kept[*e as usize]) {
            return false;
        }
        let off_rim = left.iter().any(|e| self.rims[*e as usize].is_some());
        if off_rim && !self.slides_on_rim(m, goes, &from, &to) {
            return false;
        }
        let Some(f) = draw.joins else { return true };
        // At a corner only the sides of the face that goes count. Without them the two
        // corners at the root of a fin would come together over the end of the fin.
        let side = |e: &&u32| self.sides[**e as usize].contains(&(f as usize));
        left.iter()
            .filter(side)
            .all(|e| self.freed[*e as usize] || (self.by_rule && self.is_smooth(m, *e)))
    }
}
