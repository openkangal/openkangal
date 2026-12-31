// SPDX-License-Identifier: AGPL-3.0-or-later
//! Openings that go on over a bend (docs/design/sheetmetal-flanges.md,
//! "Openings across a bend").
//!
//! Such an opening is laid out in the flat sheet. Every wall and every bend
//! it meets loses its share there, as areas in the plane; then the walls are
//! thickened, the strips of the bends are wound round their axes
//! ([`super::wound`]) and the pieces are joined at the faces they share. No
//! boolean is asked to find an edge along which a wall runs smoothly into a
//! bend: both sides have that edge from the same area.

use super::cutout::map_to;
use super::flat::{in_outline, map_loop, segment_distance};
use super::plane_region::difference;
use super::{outward, Cut, FlatPattern, Iso2, SheetError, SheetFace, SheetPart};
use crate::boolean::chart::{interior_uv, metric, FaceChart};
use crate::boolean::{unite_unmerged, BooleanResult};
use crate::brep::{CoEdge, Edge, Face, FaceId, Solid};
use crate::curve::Curve;
use crate::geom::Plane;
use crate::profile::{arc_sweep, contains, Loop, LoopKind, Region, Seg};
use crate::surface::Surface;
use crate::tol::{ANGULAR, LINEAR};
use glam::{DVec2, DVec3};
use std::collections::HashMap;

/// Corners of two pieces so near are one.
const ONE: f64 = 1e-7;

/// Faces and outlines belong together up to this distance, mm.
const SAG: f64 = 2e-2;

impl SheetPart {
    /// The cuts that go through bend `i`, in the plane coordinates of its
    /// support, each with its number there.
    pub(super) fn bend_cuts(&self, i: usize) -> impl Iterator<Item = (usize, &Cut)> {
        let b = &self.bends[i];
        let cuts = self.walls[b.parent].cuts.iter().enumerate();
        cuts.filter(|(_, c)| b.cuts.contains(&c.tag))
    }

    /// The flat strip of bend `i` in the plane coordinates of its support.
    pub(super) fn strip(&self, i: usize) -> Region {
        let b = &self.bends[i];
        let [pa, pb] = b.edge_points;
        let o = outward(pa, pb) * b.allowance();
        Region {
            outer: Loop::polygon(vec![pb, pa, pa + o, pb + o], vec![0, 1, 2, 3]),
            holes: Vec::new(),
        }
    }

    /// What the cuts leave of the strip of bend `i`.
    pub(super) fn bend_regions(&self, i: usize) -> Result<Vec<Region>, SheetError> {
        let cuts: Vec<Region> = self.bend_cuts(i).map(|(_, c)| c.region.clone()).collect();
        difference(&self.strip(i), &cuts)
    }

    /// Whether the flat point `d` of the strip of bend `i` (in its support's
    /// plane coordinates) lies in an opening.
    pub(super) fn open_in_bend(&self, i: usize, d: DVec2) -> bool {
        self.bend_cuts(i).any(|(_, c)| {
            let ring = c.region.outer.outline();
            contains(&ring, d) && nearest_edge(&c.region.outer, d).0 > SAG
        })
    }

    /// The edge of a cut whose face passes nearest to the point `p` of the
    /// folded sheet: in a wall, or in a bend a cut goes through. Any kind of
    /// edge, splines too.
    pub fn cut_at(&self, p: DVec3) -> Option<SheetFace> {
        if self.validate().is_err() {
            return None;
        }
        let t = self.params.thickness;
        let band = self.offset - LINEAR..=self.offset + t + LINEAR;
        let mut best: Option<(f64, SheetFace)> = None;
        let mut look = |wall: usize, cut: usize, c: &Cut, q: DVec2| {
            let rings = std::iter::once(&c.region.outer).chain(&c.region.holes);
            for (ring, l) in rings.enumerate() {
                let (off, edge) = nearest_edge(l, q);
                if off <= SAG && best.is_none_or(|(b, _)| off < b) {
                    let face = SheetFace::Cut {
                        wall,
                        cut,
                        ring,
                        edge,
                    };
                    best = Some((off, face));
                }
            }
        };
        for (w, wall) in self.walls.iter().enumerate() {
            if !band.contains(&(p - wall.plane.origin).dot(wall.plane.normal())) {
                continue;
            }
            let q = wall.plane.project(p);
            let outer = wall.region.outer.outline();
            if in_outline(&outer, &[], q) || nearest_edge(&wall.region.outer, q).0 <= SAG {
                for (k, c) in wall.cuts.iter().enumerate() {
                    look(w, k, c, q);
                }
            }
        }
        for (i, b) in self.bends.iter().enumerate() {
            if b.cuts.is_empty() {
                continue;
            }
            let (phi, r, along) = self.bend_frame(i).locate(p);
            let held = (b.radius - LINEAR..=b.radius + b.thickness + LINEAR).contains(&r)
                && (-1e-6..=b.angle + 1e-6).contains(&phi)
                && (-LINEAR..=b.length() + LINEAR).contains(&along);
            if held {
                let [pa, pb] = b.edge_points;
                let q = pa
                    + outward(pa, pb) * (phi * b.neutral_radius())
                    + (pb - pa).normalize() * along;
                for (k, c) in self.bend_cuts(i) {
                    look(b.parent, k, c, q);
                }
            }
        }
        best.map(|b| b.1)
    }

    /// [`SheetPart::cut_at`] at a point inside face `face` of the folded
    /// solid.
    pub fn cut_face_record(&self, solid: &Solid, face: FaceId) -> Option<SheetFace> {
        self.cut_at(inside(solid, face)?)
    }
}

/// A point inside a face.
pub fn inside(solid: &Solid, face: FaceId) -> Option<DVec3> {
    let f = solid.faces.get(face)?;
    let ch = FaceChart::new(&solid.vertices, &solid.edges, f).ok()?;
    let uv = interior_uv(&ch.polys, metric(&ch.surface, (ch.lo + ch.hi) / 2.0))?;
    Some(ch.surface.eval(uv))
}

/// The edge of `l` nearest to `q`, and how far off it is: from the arc or spline
/// itself. The chords it is drawn with lie the farther off the larger it is, and
/// a face of a large opening would belong to none.
pub(super) fn nearest_edge(l: &Loop, q: DVec2) -> (f64, usize) {
    if let LoopKind::Circle { center, radius } = l.kind {
        return ((q.distance(center) - radius).abs(), 0);
    }
    let n = l.points.len();
    let off = |i: usize| {
        let (a, b) = (l.points[i], l.points[(i + 1) % n]);
        match &l.segs[i] {
            Seg::Line => segment_distance(q, q, a, b),
            Seg::Arc {
                center,
                radius,
                ccw,
            } => {
                let (from, to) = if *ccw { (a, b) } else { (b, a) };
                match arc_sweep(*center, from, q) <= arc_sweep(*center, from, to) {
                    true => (q.distance(*center) - radius).abs(),
                    false => q.distance(a).min(q.distance(b)),
                }
            }
            Seg::Spline { curve, .. } => curve.closest(q).1.distance(q),
        }
    };
    (0..n)
        .map(|i| (off(i), i))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or((f64::INFINITY, 0))
}

/// `region` in the coordinates `iso` maps to.
pub(super) fn map_region(region: &Region, iso: &Iso2) -> Region {
    Region {
        outer: map_loop(&region.outer, iso),
        holes: region.holes.iter().map(|h| map_loop(h, iso)).collect(),
    }
}

/// Do two closed outlines cover common ground?
fn overlap(a: &[DVec2], b: &[DVec2]) -> bool {
    let sides = |r: &[DVec2]| -> Vec<[DVec2; 2]> {
        let next = r.iter().cycle().skip(1);
        r.iter().zip(next).map(|(p, q)| [*p, *q]).collect()
    };
    let turn = |o: DVec2, p: DVec2, q: DVec2| (p - o).perp_dot(q - o);
    let (sa, sb) = (sides(a), sides(b));
    a.iter().any(|p| contains(b, *p))
        || b.iter().any(|p| contains(a, *p))
        || sa.iter().any(|[p, q]| {
            contains(b, (*p + *q) / 2.0)
                || sb.iter().any(|[c, d]| {
                    turn(*c, *d, *p) * turn(*c, *d, *q) < 0.0
                        && turn(*p, *q, *c) * turn(*p, *q, *d) < 0.0
                })
        })
}

/// The wall in whose face `plane` lies and beside which a profile drawn there
/// meets the flat strip of a bend.
pub(super) fn beside_bend(part: &SheetPart, plane: &Plane, regions: &[Region]) -> Option<usize> {
    let isos = part.flat_maps();
    let n = plane.normal();
    (0..part.walls.len()).find(|&w| {
        let own = &part.walls[w].plane;
        let h = (plane.origin - own.origin).dot(own.normal()) - part.offset;
        let on_it = n.cross(own.normal()).length() <= ANGULAR.max(1e-7)
            && (-LINEAR..=part.params.thickness + LINEAR).contains(&h);
        on_it
            && part.bends.iter().enumerate().any(|(i, b)| {
                let there = isos[w].then(&isos[b.parent].inverse());
                (b.parent == w || b.child == w)
                    && regions.iter().any(|r| {
                        let cut = map_loop(&map_to(&r.outer, plane, own), &there);
                        overlap(&cut.outline(), &part.strip(i).outer.outline())
                    })
            })
    })
}

/// Lays `region`, in the plane coordinates of wall `from`, on the flat sheet
/// and cuts it out of every wall and bend it meets there. `false` when it
/// meets none.
pub(super) fn lay_out(part: &mut SheetPart, from: usize, region: &Region, tag: usize) -> bool {
    let isos = part.flat_maps();
    let there = |w: usize| isos[from].then(&isos[w].inverse());
    let on = |w: usize| map_region(region, &there(w));
    let mut bends = Vec::new();
    let mut walls = vec![false; part.walls.len()];
    for (i, b) in part.bends.iter().enumerate() {
        let cut = on(b.parent).outer.outline();
        if overlap(&cut, &part.strip(i).outer.outline()) {
            bends.push(i);
            walls[b.parent] = true;
            walls[b.child] = true;
        }
    }
    for (w, met) in walls.iter_mut().enumerate() {
        let cut = on(w).outer.outline();
        *met |= overlap(&cut, &part.walls[w].region.outer.outline());
    }
    let shares = (0..walls.len())
        .filter(|w| walls[*w])
        .map(|w| (w, on(w)))
        .collect::<Vec<_>>();
    for i in bends {
        if !part.bends[i].cuts.contains(&tag) {
            part.bends[i].cuts.push(tag);
        }
    }
    let met = !shares.is_empty();
    for (w, region) in shares {
        part.walls[w].cuts.push(Cut { tag, region });
    }
    met
}

/// How the walls and bends of a sheet become solids: folded, or side by side
/// in the plane.
pub(super) struct Shapes<'a> {
    pub part: &'a SheetPart,
    /// A wall that no opening leaves over a bend, and a bend without one.
    pub wall: &'a dyn Fn(usize) -> Result<Solid, SheetError>,
    pub bend: &'a dyn Fn(usize) -> Result<Solid, SheetError>,
    /// What is left of a wall or a strip, in the wall's or the support's
    /// plane coordinates.
    pub wall_left: &'a dyn Fn(usize, &[Region]) -> Result<Solid, SheetError>,
    pub bend_left: &'a dyn Fn(usize, &[Region]) -> Result<Solid, SheetError>,
}

impl Shapes<'_> {
    /// All of them as one solid. Walls and bends that share an opening are
    /// joined at their common faces, the others united without merging.
    pub(super) fn assemble(&self) -> Result<Solid, SheetError> {
        let add = |solid: Solid, piece: Solid| -> Result<Solid, SheetError> {
            match unite_unmerged(&solid, &piece).map_err(SheetError::Boolean)? {
                BooleanResult::Solid { solid, .. } => Ok(solid),
                BooleanResult::Empty => Err(SheetError::BadValue("the sheet has no material")),
            }
        };
        let mut solid = self.group(0)?;
        for i in self.part.bend_order() {
            let b = &self.part.bends[i];
            if b.cuts.is_empty() {
                for piece in [Some((self.bend)(i)?), self.group(b.child)?] {
                    solid = match (solid, piece) {
                        (Some(solid), Some(piece)) => Some(add(solid, piece)?),
                        (one, other) => one.or(other),
                    };
                }
            }
        }
        solid.ok_or(SheetError::BadValue("the sheet has no material"))
    }

    /// Wall `w` with everything that hangs on it over bends with openings;
    /// `None` for a bare wall by itself.
    fn group(&self, w: usize) -> Result<Option<Solid>, SheetError> {
        let part = self.part;
        let mut walls = vec![w];
        let mut bends = Vec::new();
        let mut next = 0;
        while let Some(&at) = walls.get(next) {
            next += 1;
            for (i, b) in part.bends.iter().enumerate() {
                if b.parent == at && !b.cuts.is_empty() {
                    bends.push(i);
                    walls.push(b.child);
                }
            }
        }
        if bends.is_empty() {
            return match part.is_bare(w) {
                true => Ok(None),
                false => (self.wall)(w).map(Some),
            };
        }
        let isos = part.flat_maps();
        let mut pieces = Vec::new();
        for &w in walls.iter().filter(|w| !part.is_bare(**w)) {
            let cuts: Vec<Region> = (part.walls[w].cuts.iter())
                .map(|c| c.region.clone())
                .collect();
            let mut left = difference(&part.walls[w].region, &cuts)?;
            let ends = bend_ends(part, &isos, &bends, w);
            for r in &mut left {
                for p in &ends {
                    divide(&mut r.outer, *p);
                }
            }
            pieces.push((self.wall_left)(w, &left)?);
        }
        for &i in &bends {
            pieces.push((self.bend_left)(i, &part.bend_regions(i)?)?);
        }
        Ok(Some(join(&pieces)))
    }
}

/// Where the strips of `bends` begin and end on the edges of wall `w`.
fn bend_ends(part: &SheetPart, isos: &[Iso2], bends: &[usize], w: usize) -> Vec<DVec2> {
    let mut out = Vec::new();
    for b in bends.iter().map(|i| &part.bends[*i]) {
        let [pa, pb] = b.edge_points;
        if b.parent == w {
            out.extend([pa, pb]);
        }
        if b.child == w {
            let o = outward(pa, pb) * b.allowance();
            let to_child = isos[b.parent].then(&isos[w].inverse());
            out.extend([pa + o, pb + o].map(|q| to_child.apply(q)));
        }
    }
    out
}

/// Divides the straight edge of `l` that `p` lies on at `p`.
fn divide(l: &mut Loop, p: DVec2) {
    let n = l.points.len();
    let on = (0..n).find(|&i| {
        let (a, b) = (l.points[i], l.points[(i + 1) % n]);
        l.segs.get(i) == Some(&Seg::Line)
            && segment_distance(p, p, a, b) <= LINEAR
            && p.distance(a).min(p.distance(b)) > LINEAR
    });
    if let Some(i) = on {
        let src = l.src[i];
        l.points.insert(i + 1, p);
        l.segs.insert(i + 1, Seg::Line);
        l.src.insert(i + 1, src);
    }
}

/// The corners of a face with four edges, flat with straight ones or a piece
/// of a cylinder between two arcs, and its normal out of the material (that in
/// the middle of its arcs).
fn straight_face(solid: &Solid, face: &Face) -> Option<(Vec<usize>, DVec3)> {
    let [ring] = face.loops.as_slice() else {
        return None;
    };
    if ring.len() != 4 {
        return None;
    }
    let arc = ring.iter().map(|ce| &solid.edges[ce.edge]);
    let mut arcs = arc.filter(|e| !matches!(e.curve, Curve::Line(_)));
    let normal = match &face.surface {
        Surface::Cylinder(_) => {
            let e = arcs.next()?;
            let round = |e: &Edge| matches!(e.curve, Curve::Circle(_));
            if !round(e) || !arcs.all(round) {
                return None;
            }
            let middle = e.eval(0.5 * (e.t0 + e.t1));
            face.normal(face.surface.project(middle))
        }
        _ if arcs.next().is_some() => return None,
        _ => face.plane()?.normal(),
    };
    Some((
        ring.iter().map(|ce| solid.coedge_start(*ce)).collect(),
        normal,
    ))
}

/// The pieces as one solid: where two of them stand on each other with the
/// same face, both faces go and the edges around them become one.
pub(super) fn join(pieces: &[Solid]) -> Solid {
    let all = Solid::side_by_side(&pieces.iter().collect::<Vec<_>>());
    let ends: Vec<(usize, Vec<usize>, DVec3)> = (all.faces.iter().enumerate())
        .filter_map(|(f, face)| straight_face(&all, face).map(|(v, n)| (f, v, n)))
        .collect();
    let mut gone = vec![false; all.faces.len()];
    let mut vertex: Vec<usize> = (0..all.vertices.len()).collect();
    let mut edge: Vec<(usize, bool)> = (0..all.edges.len()).map(|e| (e, false)).collect();
    let place = |v: usize| all.vertices[v];
    for (k, (f, vf, nf)) in ends.iter().enumerate() {
        for (g, vg, ng) in &ends[k + 1..] {
            if gone[*f] || gone[*g] || nf.dot(*ng) > -1.0 + 1e-9 {
                continue;
            }
            let twin = |v: &usize| {
                let near = |w: &&usize| place(**w).distance(place(*v)) <= ONE;
                vg.iter().find(near).copied()
            };
            let Some(twins) = vf.iter().map(twin).collect::<Option<Vec<_>>>() else {
                continue;
            };
            gone[*f] = true;
            gone[*g] = true;
            for (v, w) in vf.iter().zip(twins) {
                let (v, w) = (root(&vertex, *v), root(&vertex, w));
                vertex[v.max(w)] = v.min(w);
            }
        }
    }
    let vertex: Vec<usize> = (0..vertex.len()).map(|v| root(&vertex, v)).collect();
    // The edges around the faces that went, one for each pair of corners.
    let mut known: HashMap<(usize, usize), usize> = HashMap::new();
    let around = (all.faces.iter().enumerate())
        .filter(|(f, _)| gone[*f])
        .flat_map(|(_, face)| face.loops.iter().flatten());
    for ce in around {
        let e = &all.edges[ce.edge];
        let (a, b) = (vertex[e.start], vertex[e.end]);
        let first = *known.entry((a.min(b), a.max(b))).or_insert(ce.edge);
        edge[ce.edge] = (first, vertex[all.edges[first].start] != a);
    }
    rebuilt(&all, &gone, &vertex, &edge)
}

/// The first of the things joined to `v`.
fn root(of: &[usize], mut v: usize) -> usize {
    while of[v] != v {
        v = of[v];
    }
    v
}

/// `all` without the faces that are `gone`, its corners and edges renumbered.
fn rebuilt(all: &Solid, gone: &[bool], vertex: &[usize], edge: &[(usize, bool)]) -> Solid {
    let mut out = Solid::default();
    let mut corner: HashMap<usize, usize> = HashMap::new();
    let mut line: HashMap<usize, usize> = HashMap::new();
    let mut lump: Vec<usize> = Vec::new();
    let mut owner: HashMap<usize, usize> = HashMap::new();
    for (f, face) in all.faces.iter().enumerate() {
        if gone[f] {
            continue;
        }
        let mut loops = Vec::with_capacity(face.loops.len());
        let here = lump.len();
        lump.push(here);
        for ring in &face.loops {
            let mut made = Vec::with_capacity(ring.len());
            for ce in ring {
                let (first, turned) = edge[ce.edge];
                let e = *line.entry(first).or_insert_with(|| {
                    let e = &all.edges[first];
                    let [start, end] = [e.start, e.end].map(|v| {
                        let v = vertex[v];
                        *corner
                            .entry(v)
                            .or_insert_with(|| out.add_vertex(all.vertices[v]))
                    });
                    out.edges.push(Edge {
                        start,
                        end,
                        ..e.clone()
                    });
                    out.edges.len() - 1
                });
                let other = *owner.entry(e).or_insert(here);
                let (a, b) = (root(&lump, here), root(&lump, other));
                lump[a.max(b)] = a.min(b);
                made.push(CoEdge {
                    edge: e,
                    reversed: ce.reversed != turned,
                });
            }
            loops.push(made);
        }
        out.add_face(face.surface.clone(), face.reversed, loops);
    }
    close_rings(&mut out);
    for first in 0..lump.len() {
        if lump[first] == first {
            let own = (0..lump.len()).filter(|f| root(&lump, *f) == first);
            out.add_lump(own.collect());
        }
    }
    out
}

/// Where a bend goes a whole turn its two ends stood on each other, and an edge
/// is used twice by one face: a seam of a round face. A flat end has become a
/// ring there, of two outlines without that edge.
fn close_rings(solid: &mut Solid) {
    let mut dropped = vec![false; solid.edges.len()];
    for face in &mut solid.faces {
        let flat = matches!(face.surface, Surface::Plane(_));
        let mut done = Vec::with_capacity(face.loops.len());
        for ring in std::mem::take(&mut face.loops) {
            let twice = (0..ring.len()).find_map(|i| {
                let same = |j: &usize| ring[*j].edge == ring[i].edge;
                (i + 1..ring.len()).find(same).map(|j| (i, j))
            });
            match twice {
                Some((i, j)) if flat => {
                    dropped[ring[i].edge] = true;
                    let inner = ring[i + 1..j].to_vec();
                    let mut outer = ring[j + 1..].to_vec();
                    outer.extend_from_slice(&ring[..i]);
                    // The outline with the wider first edge lies outside.
                    let wide = |l: &[CoEdge]| {
                        let arc = l.first().map(|ce| &solid.edges[ce.edge].curve);
                        match arc {
                            Some(Curve::Circle(c)) => c.radius,
                            _ => 0.0,
                        }
                    };
                    match wide(&outer) >= wide(&inner) {
                        true => done.extend([outer, inner]),
                        false => done.extend([inner, outer]),
                    }
                }
                Some((i, _)) => {
                    solid.edges[ring[i].edge].seam = true;
                    done.push(ring);
                }
                None => done.push(ring),
            }
        }
        face.loops = done;
    }
    if !dropped.contains(&true) {
        return;
    }
    // The numbers without the edges that went.
    let mut number = Vec::with_capacity(dropped.len());
    let mut next = 0;
    for gone in &dropped {
        number.push(next);
        next += usize::from(!gone);
    }
    let mut at = 0;
    solid.edges.retain(|_| {
        at += 1;
        !dropped[at - 1]
    });
    for ce in solid
        .faces
        .iter_mut()
        .flat_map(|f| f.loops.iter_mut().flatten())
    {
        ce.edge = number[ce.edge];
    }
}

impl FlatPattern {
    /// The middle line of every bend, in flat coordinates, without the
    /// stretches in openings: the bend and the piece of its line.
    pub fn fold_lines(&self) -> Vec<(usize, [DVec2; 2])> {
        let rings: Vec<Vec<DVec2>> = std::iter::once(&self.region.outer)
            .chain(&self.region.holes)
            .map(Loop::outline)
            .collect();
        let mut out = Vec::new();
        for (i, pair) in self.bend_lines().chunks_exact(2).enumerate() {
            let [a, b] = [0, 1].map(|k| (pair[0][k] + pair[1][k]) / 2.0);
            if self.part.bends[i].cuts.is_empty() {
                out.push((i, [a, b]));
                continue;
            }
            let mut at = vec![0.0, 1.0];
            for ring in &rings {
                for (p, q) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    let (d, s) = (b - a, *q - *p);
                    let turn = d.perp_dot(s);
                    if turn.abs() > 1e-12 {
                        let t = (*p - a).perp_dot(s) / turn;
                        let u = (*p - a).perp_dot(d) / turn;
                        if (0.0..=1.0).contains(&u) && t > 0.0 && t < 1.0 {
                            at.push(t);
                        }
                    }
                }
            }
            at.sort_by(f64::total_cmp);
            for w in at.windows(2) {
                let mid = a.lerp(b, 0.5 * (w[0] + w[1]));
                let held = contains(&rings[0], mid) && !rings[1..].iter().any(|r| contains(r, mid));
                if held && (w[1] - w[0]) * a.distance(b) > LINEAR {
                    out.push((i, [a.lerp(b, w[0]), a.lerp(b, w[1])]));
                }
            }
        }
        out
    }
}
