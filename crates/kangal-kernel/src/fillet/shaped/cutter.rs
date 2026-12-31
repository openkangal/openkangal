// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surgery on a solid's boundary: a closed curve drawn on it parts the skin
//! that goes from the skin that stays, and new faces take the place of what
//! goes (docs/design/fillet-options.md §3).
//!
//! The caller draws the curve edge by edge ([`Cutter::draw`] on a face,
//! [`Cutter::along`] an edge that is there already) and says of every piece
//! which way it runs with the skin that goes on its left, seen from outside.
//! Every face the curve crosses is then traced anew, and what goes is found
//! by walking from the curve over the edges that are not part of it.

use super::super::general::{drop_edges, GeneralError};
use crate::boolean::chart::{area, use_tangent, FaceChart, Where};
use crate::brep::{CoEdge, EdgeId, Face, FaceId, Solid, VertexId};
use crate::curve::{nearest_periodic, Curve};
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// Nearer than this to a vertex or an edge a point lies on it.
const ON: f64 = tol::LINEAR / 2.0;
/// Directions nearer than this are compared farther along their edges.
const SAME_WAY: f64 = 1e-5;

/// A face to put in: its surface, the outward normal at a point of it (to
/// orient it) and its loops, each running with the face on its left.
pub(super) struct Patch {
    pub surface: Surface,
    pub at: DVec3,
    pub outward: DVec3,
    pub loops: Vec<Vec<CoEdge>>,
}

/// What [`Cutter::finish`] makes.
pub(super) struct Cut {
    pub solid: Solid,
    /// For every face of `solid` the input face it is (a piece of); `None`
    /// for the patches, which come last, in their order.
    pub from: Vec<Option<FaceId>>,
}

pub(super) struct Cutter {
    pub out: Solid,
    /// The pieces an input edge was split into, in its direction.
    pieces: BTreeMap<EdgeId, Vec<EdgeId>>,
    /// The edges drawn on each face.
    drawn: BTreeMap<FaceId, Vec<EdgeId>>,
    /// The curve: each piece running with the skin that goes on its left.
    cut: Vec<CoEdge>,
    /// Vertices added inside faces.
    fresh: Vec<VertexId>,
    /// Edges drawn on two faces that become one: the first of each two.
    twins: Vec<[EdgeId; 2]>,
}

/// One loop of a face while it is known whether it stays.
struct Node {
    face: FaceId,
    ces: Vec<CoEdge>,
    /// It holds a piece of the curve.
    cut: bool,
    stays: Option<bool>,
}

fn does_not_fit(faces: impl IntoIterator<Item = FaceId>) -> GeneralError {
    let mut v: Vec<FaceId> = faces.into_iter().collect();
    v.sort_unstable();
    v.dedup();
    GeneralError::DoesNotFit(v)
}

const ODD: GeneralError =
    GeneralError::Unsupported("the fillet meets its faces in a way not supported yet");

impl Cutter {
    pub fn new(solid: &Solid) -> Cutter {
        Cutter {
            out: solid.clone(),
            pieces: BTreeMap::new(),
            drawn: BTreeMap::new(),
            cut: Vec::new(),
            fresh: Vec::new(),
            twins: Vec::new(),
        }
    }

    /// The pieces of input edge `e`.
    pub fn pieces(&self, e: EdgeId) -> Vec<EdgeId> {
        self.pieces.get(&e).cloned().unwrap_or(vec![e])
    }

    /// The parameter of `p` on edge `e`, within or next to its range.
    fn param(&self, e: EdgeId, p: DVec3) -> f64 {
        let edge = &self.out.edges[e];
        let t = edge.curve.project(p);
        match edge.curve.period() {
            Some(period) => nearest_periodic(t, 0.5 * (edge.t0 + edge.t1), period),
            None => t,
        }
    }

    /// The vertex at point `p` of input edge `e`: one that is there, or a
    /// new one that splits the edge. `None`: `p` does not lie on it.
    pub fn split(&mut self, e: EdgeId, p: DVec3) -> Option<VertexId> {
        for piece in self.pieces(e) {
            let edge = &self.out.edges[piece];
            for v in [edge.start, edge.end] {
                if self.out.vertices[v].distance(p) <= ON {
                    return Some(v);
                }
            }
        }
        let mut found = None;
        for (i, piece) in self.pieces(e).into_iter().enumerate() {
            let t = self.param(piece, p);
            let edge = &self.out.edges[piece];
            if t > edge.t0 && t < edge.t1 && edge.eval(t).distance(p) <= ON {
                found = Some((i, piece, t));
                break;
            }
        }
        let (i, piece, t) = found?;
        let v = self.out.add_vertex(self.out.edges[piece].eval(t));
        let edge = self.out.edges[piece].clone();
        let rest = self
            .out
            .add_edge(edge.curve, [t, edge.t1], v, edge.end, edge.seam);
        let first = &mut self.out.edges[piece];
        first.t1 = t;
        first.end = v;
        for lp in self.out.faces.iter_mut().flat_map(|f| f.loops.iter_mut()) {
            let mut k = 0;
            while k < lp.len() {
                if lp[k].edge == piece {
                    if lp[k].reversed {
                        lp.insert(k, CoEdge::rev(rest));
                    } else {
                        lp.insert(k + 1, CoEdge::fwd(rest));
                    }
                    k += 1;
                }
                k += 1;
            }
        }
        let list = self.pieces.entry(e).or_insert(vec![e]);
        list.insert(i + 1, rest);
        Some(v)
    }

    /// The vertex at point `p` of face `f`: on its boundary, one already
    /// drawn, or a new one inside it.
    pub fn vertex(&mut self, f: FaceId, p: DVec3) -> VertexId {
        if let Some(&v) = self
            .fresh
            .iter()
            .find(|&&v| self.out.vertices[v].distance(p) <= ON)
        {
            return v;
        }
        let mut edges: Vec<EdgeId> = self.out.faces[f]
            .loops
            .iter()
            .flatten()
            .map(|ce| ce.edge)
            .collect();
        edges.sort_unstable();
        edges.dedup();
        for e in edges {
            // The input edge the piece belongs to.
            let own = self
                .pieces
                .iter()
                .find(|(_, v)| v.contains(&e))
                .map_or(e, |(&k, _)| k);
            if let Some(v) = self.split(own, p) {
                return v;
            }
        }
        let v = self.out.add_vertex(p);
        self.fresh.push(v);
        v
    }

    /// Whether vertex `v` was added inside a face.
    pub fn is_inside(&self, v: VertexId) -> bool {
        self.fresh.contains(&v)
    }

    /// `copy`, drawn along `edge` on another face, is the same edge.
    pub fn same(&mut self, edge: EdgeId, copy: EdgeId) {
        self.twins.push([edge, copy]);
    }

    /// Parts an edge that no face of the body uses yet at its point `p`: the
    /// edge keeps the first piece, the rest is new.
    pub fn part_new(&mut self, e: EdgeId, p: DVec3) -> Option<EdgeId> {
        let t = self.param(e, p);
        let edge = self.out.edges[e].clone();
        if t <= edge.t0 || t >= edge.t1 || edge.eval(t).distance(p) > ON {
            return None;
        }
        let v = self.out.add_vertex(edge.eval(t));
        let rest = [t, edge.t1];
        let rest = self.out.add_edge(edge.curve, rest, v, edge.end, edge.seam);
        let first = &mut self.out.edges[e];
        first.t1 = t;
        first.end = v;
        Some(rest)
    }

    /// Lets the straight edge `e`, which was drawn from or to vertex `from`,
    /// run on to vertex `to`, or end there before it. Whether it could.
    pub fn lengthen(&mut self, e: EdgeId, from: VertexId, to: VertexId) -> bool {
        let p = self.out.vertices[to];
        let edge = &mut self.out.edges[e];
        let t = edge.curve.project(p);
        let straight = matches!(edge.curve, Curve::Line(_));
        if !straight || edge.eval(t).distance(p) > ON {
            return false;
        }
        if edge.start == from {
            (edge.start, edge.t0) = (to, t);
        } else if edge.end == from {
            (edge.end, edge.t1) = (to, t);
        } else {
            return false;
        }
        edge.t0 < edge.t1
    }

    /// Draws a new edge from vertex `a` to vertex `b` on face `f`.
    pub fn draw(
        &mut self,
        f: FaceId,
        curve: Curve,
        range: [f64; 2],
        a: VertexId,
        b: VertexId,
    ) -> EdgeId {
        let e = self.out.add_edge(curve, range, a, b, false);
        self.drawn.entry(f).or_default().push(e);
        e
    }

    /// The edge between vertices `a` and `b` that is there already and
    /// passes `m`, as run from `a` to `b`.
    pub fn along(&self, a: VertexId, b: VertexId, m: DVec3) -> Option<CoEdge> {
        self.out.edges.iter().enumerate().find_map(|(e, edge)| {
            let reversed = if (edge.start, edge.end) == (a, b) {
                false
            } else if (edge.start, edge.end) == (b, a) {
                true
            } else {
                return None;
            };
            let t = self.param(e, m).clamp(edge.t0, edge.t1);
            (edge.eval(t).distance(m) <= ON).then_some(CoEdge { edge: e, reversed })
        })
    }

    /// The way from vertex `from` to vertex `to` along the input edges
    /// `edges`, as the faces `faces` run along them.
    pub fn walk(
        &self,
        edges: &[EdgeId],
        faces: &[FaceId],
        from: VertexId,
        to: VertexId,
    ) -> Option<Vec<CoEdge>> {
        let pieces: Vec<EdgeId> = edges.iter().flat_map(|&e| self.pieces(e)).collect();
        let uses: Vec<CoEdge> = faces
            .iter()
            .flat_map(|&f| self.out.faces[f].loops.iter().flatten())
            .copied()
            .filter(|ce| pieces.contains(&ce.edge))
            .collect();
        let ends = |ce: &CoEdge| {
            let e = &self.out.edges[ce.edge];
            if ce.reversed {
                (e.end, e.start)
            } else {
                (e.start, e.end)
            }
        };
        let (mut at, mut way) = (from, Vec::new());
        while way.is_empty() || at != to {
            let next = uses.iter().find(|ce| ends(ce).0 == at)?;
            if way.contains(next) {
                return None;
            }
            way.push(*next);
            at = ends(next).1;
        }
        Some(way)
    }

    /// Adds `ce` to the curve; what goes lies on its left.
    pub fn cut(&mut self, ce: CoEdge) {
        self.cut.push(ce);
    }

    /// Parts the skin along the curve and puts `patches` in. `may_go` says
    /// whether an input face may go as a whole.
    pub fn finish(
        mut self,
        patches: Vec<Patch>,
        may_go: &dyn Fn(FaceId) -> bool,
    ) -> Result<Cut, GeneralError> {
        let mut nodes = self.nodes()?;
        self.part(&mut nodes)?;
        let inputs = self.out.faces.len();
        // The pieces of every face that stay.
        let mut kept: Vec<Vec<Vec<Vec<CoEdge>>>> = vec![Vec::new(); inputs];
        for (f, kept) in kept.iter_mut().enumerate() {
            let own: Vec<&Node> = nodes.iter().filter(|n| n.face == f).collect();
            let stay = |n: &&&Node| n.stays == Some(true);
            if own.iter().filter(stay).count() == own.len() && !self.drawn.contains_key(&f) {
                kept.push(self.out.faces[f].loops.clone());
                continue;
            }
            *kept = self.regroup(f, &own)?;
            if kept.is_empty() && !may_go(f) {
                return Err(does_not_fit([f]));
            }
        }
        let shell_of = |f: FaceId| self.out.shells.iter().position(|s| s.faces.contains(&f));
        let mut home = None;
        let mut faces = Vec::new();
        let mut from = Vec::new();
        let mut shells = vec![Vec::new(); self.out.shells.len()];
        for (f, pieces) in kept.into_iter().enumerate() {
            let shell = shell_of(f).ok_or(ODD)?;
            if self.drawn.contains_key(&f) {
                home = Some(shell);
            }
            for loops in pieces {
                shells[shell].push(faces.len());
                from.push(Some(f));
                faces.push(Face {
                    loops,
                    ..self.out.faces[f].clone()
                });
            }
        }
        let home = home.ok_or(ODD)?;
        for p in patches {
            let uv = p.surface.project(p.at);
            let side = p.surface.normal(uv).dot(p.outward);
            if side.abs() <= 1e-3 {
                return Err(ODD);
            }
            shells[home].push(faces.len());
            from.push(None);
            faces.push(Face {
                surface: p.surface,
                reversed: side < 0.0,
                loops: p.loops,
            });
        }
        for ce in faces.iter_mut().flat_map(|f| &mut f.loops).flatten() {
            let twin = self.twins.iter().find(|t| t[1] == ce.edge);
            ce.edge = twin.map_or(ce.edge, |t| t[0]);
        }
        self.out.faces = faces;
        for (s, faces) in self.out.shells.iter_mut().zip(shells) {
            s.faces = faces;
        }
        let used = self.out.edge_use_counts();
        // A seam with one side gone parts two faces now.
        for (e, edge) in self.out.edges.iter_mut().enumerate() {
            let twice = |f: &Face| f.loops.iter().flatten().filter(|c| c.edge == e).count() == 2;
            edge.seam = edge.seam && self.out.faces.iter().any(twice);
        }
        let unused: Vec<EdgeId> = (0..used.len()).filter(|&e| used[e] == 0).collect();
        drop_edges(&mut self.out, &unused);
        Ok(Cut {
            solid: self.out,
            from,
        })
    }

    /// The loops of every face: traced anew where something was drawn.
    fn nodes(&self) -> Result<Vec<Node>, GeneralError> {
        let mut nodes = Vec::new();
        for (f, face) in self.out.faces.iter().enumerate() {
            let loops = match self.drawn.get(&f) {
                Some(new) => self.trace(face, new).ok_or(ODD)?,
                None => face.loops.clone(),
            };
            for ces in loops {
                nodes.push(Node {
                    face: f,
                    cut: ces.iter().any(|ce| self.on_curve(ce.edge)),
                    ces,
                    stays: None,
                });
            }
        }
        Ok(nodes)
    }

    fn on_curve(&self, e: EdgeId) -> bool {
        self.cut.iter().any(|c| c.edge == e)
    }

    /// The loops of `face` with the edges `new` drawn on it, both ways
    /// round.
    fn trace(&self, face: &Face, new: &[EdgeId]) -> Option<Vec<Vec<CoEdge>>> {
        let edges = &self.out.edges;
        let ends = |ce: &CoEdge| {
            let e = &edges[ce.edge];
            if ce.reversed {
                (e.end, e.start)
            } else {
                (e.start, e.end)
            }
        };
        let mut uses: Vec<CoEdge> = Vec::new();
        let mut after: Vec<Option<usize>> = Vec::new();
        for lp in &face.loops {
            let first = uses.len();
            for (i, ce) in lp.iter().enumerate() {
                uses.push(*ce);
                after.push(Some(first + (i + 1) % lp.len()));
            }
        }
        for &e in new {
            uses.extend([CoEdge::fwd(e), CoEdge::rev(e)]);
            after.extend([None, None]);
        }
        let met = |v: VertexId| {
            new.iter()
                .any(|&e| edges[e].start == v || edges[e].end == v)
        };
        let mut next = vec![0; uses.len()];
        for (i, ce) in uses.iter().enumerate() {
            let v = ends(ce).1;
            if let Some(n) = after[i].filter(|_| !met(v)) {
                next[i] = n;
                continue;
            }
            let there: Vec<usize> = (0..uses.len()).filter(|&k| ends(&uses[k]).0 == v).collect();
            // A curve that leaves the face's boundary outwards adds to the
            // face (the end of a filled edge): what lies on the curve's
            // other side is then the outside of the face.
            let (mut inside, mut outside) = (false, false);
            for (k, n) in after.iter().enumerate() {
                let Some(n) = n.filter(|_| ends(&uses[k]).1 == v) else {
                    continue;
                };
                for &d in there.iter().filter(|&&d| after[d].is_none()) {
                    match self.compare(face, uses[k], v, uses[d], uses[n]) {
                        Ordering::Less => inside = true,
                        _ => outside = true,
                    }
                }
            }
            // At a point where the boundary passes twice, a curve inside is
            // outside one of the two corners.
            let passes = (0..after.len())
                .filter(|&k| after[k].is_some() && ends(&uses[k]).1 == v)
                .count();
            if inside && outside && passes < 2 {
                return None;
            }
            let by = |a: &usize, b: &usize| self.compare(face, *ce, v, uses[*a], uses[*b]);
            next[i] = if inside || !outside {
                there.iter().copied().min_by(by)?
            } else {
                let back = |k: &usize| uses[*k].edge == ce.edge && uses[*k].reversed != ce.reversed;
                let others = there.iter().copied().filter(|k| !back(k));
                others.max_by(by).or(there.first().copied())?
            };
        }
        let mut seen = vec![false; uses.len()];
        let mut loops = Vec::new();
        for start in 0..uses.len() {
            if seen[start] {
                continue;
            }
            let (mut lp, mut i) = (Vec::new(), start);
            while !seen[i] {
                seen[i] = true;
                lp.push(uses[i]);
                i = next[i];
            }
            if i != start {
                return None;
            }
            loops.push(lp);
        }
        Some(loops)
    }

    /// Which of the co-edges `x` and `y` leaving vertex `v` is met first
    /// turning clockwise from the way back along `arriving`: the first of
    /// all keeps the face on the left.
    fn compare(
        &self,
        face: &Face,
        arriving: CoEdge,
        v: VertexId,
        x: CoEdge,
        y: CoEdge,
    ) -> Ordering {
        let p = self.out.vertices[v];
        let n = face.normal(face.surface.project(p));
        let back_ce = CoEdge {
            edge: arriving.edge,
            reversed: !arriving.reversed,
        };
        // The way a co-edge leaves `v`: its tangent, or the way to a point
        // a share of it on.
        let way = |ce: CoEdge, share: f64| -> DVec3 {
            if share == 0.0 {
                return use_tangent(&self.out.edges, ce, false).reject_from_normalized(n);
            }
            let e = &self.out.edges[ce.edge];
            let f = if ce.reversed { 1.0 - share } else { share };
            (e.eval(e.t0 + (e.t1 - e.t0) * f) - p).reject_from_normalized(n)
        };
        let turn = |ce: CoEdge, share: f64| -> f64 {
            if ce == back_ce {
                return TAU;
            }
            let (a, b) = (way(back_ce, share), way(ce, share));
            let t = (-n.dot(a.cross(b))).atan2(a.dot(b)).rem_euclid(TAU);
            // Straight back along another edge: which side shows farther on.
            if t <= SAME_WAY || t >= TAU - SAME_WAY {
                let (a, b) = (way(back_ce, 0.02), way(ce, 0.02));
                let near = (-n.dot(a.cross(b))).atan2(a.dot(b));
                return if near > 0.0 { near } else { TAU + near };
            }
            t
        };
        let (a, b) = (turn(x, 0.0), turn(y, 0.0));
        if (a - b).abs() > SAME_WAY {
            return a.total_cmp(&b);
        }
        turn(x, 0.02).total_cmp(&turn(y, 0.02))
    }

    /// Finds out of every loop whether it stays.
    fn part(&self, nodes: &mut [Node]) -> Result<(), GeneralError> {
        let mut of: BTreeMap<(EdgeId, bool), usize> = BTreeMap::new();
        for (i, n) in nodes.iter().enumerate() {
            for ce in &n.ces {
                of.insert((ce.edge, ce.reversed), i);
            }
        }
        let mut todo: Vec<(usize, bool)> = Vec::new();
        for ce in &self.cut {
            let there = |r: bool| of.get(&(ce.edge, r)).copied().ok_or(ODD);
            todo.push((there(ce.reversed)?, false));
            todo.push((there(!ce.reversed)?, true));
        }
        loop {
            while let Some((i, stays)) = todo.pop() {
                match nodes[i].stays {
                    Some(known) if known == stays => continue,
                    Some(_) => return Err(does_not_fit([nodes[i].face])),
                    None => nodes[i].stays = Some(stays),
                }
                for ce in &nodes[i].ces {
                    if !self.on_curve(ce.edge) {
                        todo.extend(of.get(&(ce.edge, !ce.reversed)).map(|&k| (k, stays)));
                    }
                }
                if !self.drawn.contains_key(&nodes[i].face) {
                    let same = |k: &usize| nodes[*k].face == nodes[i].face;
                    todo.extend((0..nodes.len()).filter(same).map(|k| (k, stays)));
                }
            }
            // A hole of a drawn face that nothing else joins to the rest.
            let Some(i) = nodes.iter().position(|n| n.stays.is_none()) else {
                return Ok(());
            };
            let f = nodes[i].face;
            if !self.drawn.contains_key(&f) {
                // A shell of its own (a void).
                todo.push((i, true));
                continue;
            }
            let going: Vec<Vec<CoEdge>> = nodes
                .iter()
                .filter(|n| n.face == f && n.stays == Some(false))
                .map(|n| n.ces.clone())
                .collect();
            let first = nodes[i].ces[0].edge;
            let p = self.out.vertices[self.out.edges[first].start];
            let inside = !going.is_empty() && self.holds(f, going, p)?;
            todo.push((i, !inside));
        }
    }

    /// Whether the part of face `f` within `loops` holds `p`.
    fn holds(&self, f: FaceId, loops: Vec<Vec<CoEdge>>, p: DVec3) -> Result<bool, GeneralError> {
        let chart = |loops| {
            let face = Face {
                loops,
                ..self.out.faces[f].clone()
            };
            FaceChart::new(&self.out.vertices, &self.out.edges, &face).map_err(|_| ODD)
        };
        // The outer loop first: the one around the largest box.
        let mut sized = Vec::new();
        for lp in loops {
            let c = chart(vec![lp.clone()])?;
            sized.push(((c.hi - c.lo).element_product(), lp));
        }
        sized.sort_by(|a, b| b.0.total_cmp(&a.0));
        let c = chart(sized.into_iter().map(|x| x.1).collect())?;
        // An outer loop run clockwise bounds what lies outside it. (One round
        // a cylinder has no inside.)
        let free = |s: &Surface| {
            matches!(
                s,
                Surface::Plane(_) | Surface::Extrusion(_) | Surface::Bspline(_)
            )
        };
        let round = !free(&c.surface) && c.hi.x - c.lo.x > 0.9 * TAU;
        let sense = if c.reversed { -1.0 } else { 1.0 };
        let turned = !round && c.polys.first().is_some_and(|p| sense * area(p) < 0.0);
        Ok((c.contains(p) == Where::In) != turned)
    }

    /// The faces the loops of `f` that stay make.
    fn regroup(&self, f: FaceId, own: &[&Node]) -> Result<Vec<Vec<Vec<CoEdge>>>, GeneralError> {
        let staying = |cut: bool| {
            own.iter()
                .filter(move |n| n.stays == Some(true) && n.cut == cut)
                .map(|n| n.ces.clone())
        };
        let whole: Vec<Vec<CoEdge>> = staying(false).collect();
        let mut parts: Vec<Vec<Vec<CoEdge>>> = staying(true).map(|l| vec![l]).collect();
        match parts.len() {
            0 if whole.is_empty() => Ok(Vec::new()),
            0 => Ok(vec![whole]),
            1 => {
                // The input's outer loop stays first if it is there.
                let outer = self.out.faces[f].loops.first();
                let at = whole.iter().position(|l| Some(l) == outer);
                let mut loops = whole;
                let own = parts.remove(0).remove(0);
                loops.insert(usize::from(at.is_some()), own);
                if let Some(at) = at.filter(|&a| a > 0) {
                    let first = loops.remove(at + 1);
                    loops.insert(0, first);
                }
                Ok(vec![loops])
            }
            _ => {
                for lp in whole {
                    let e = &self.out.edges[lp[0].edge];
                    let p = self.out.vertices[e.start];
                    let mut home = None;
                    for (k, part) in parts.iter().enumerate() {
                        if self.holds(f, part.clone(), p)? {
                            home = Some(k);
                        }
                    }
                    parts[home.ok_or(ODD)?].push(lp);
                }
                Ok(parts)
            }
        }
    }
}
