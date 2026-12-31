// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thin solid read as a sheet (docs/design/sheetmetal-from-solid.md): its
//! flat faces in pairs as far apart as the sheet is thick are walls, round ones
//! between them bends. Where two walls meet in a sharp edge the sheet is bent
//! there, or cut open.
//!
//! One skin is walked from the base from edge to edge. The other skin is the
//! proof: every wall has a face opposite, every rim stands square on both, and
//! no face is left over.

use super::*;
use crate::boolean::point_in_solid;
use crate::brep::EdgeId;
use crate::curve::Curve;
use crate::profile::circle_points;
use std::collections::HashMap;

/// Lengths of a read solid that agree so well are equal, a share of the
/// thickness.
const EVEN: f64 = 1e-3;

/// Directions that agree so well are parallel, radians.
const PARALLEL: f64 = 1e-4;

/// How the solid is to be read.
pub struct ReadSpec<'a> {
    /// The face that lies on the plane of the flat sheet; `None`: the largest.
    pub base: Option<FaceId>,
    /// Sharp edges to cut open, on either skin.
    pub open: Vec<EdgeId>,
    /// The inner radius of the bends at sharp edges.
    pub radius: f64,
    /// Between the ends of two walls at an edge cut open.
    pub gap: f64,
    /// The K factor of a bend of this inner radius and turn.
    pub k: &'a dyn Fn(f64, f64) -> Option<KFactor>,
}

/// Why a solid is no sheet.
#[derive(Clone, Debug, PartialEq)]
pub enum ReadError {
    /// No two flat faces with material between them.
    NoSheet,
    /// The flat faces are mostly this far apart, not as the sheet is thick.
    Thickness(f64),
    /// Two distances share the flat faces about evenly.
    Two([f64; 2]),
    /// Faces that are neither wall nor bend nor rim, and what is wrong.
    Faces(Vec<FaceId>, &'static str),
    /// These walls close to a ring over round bends only.
    Ring(Vec<FaceId>),
    Sheet(SheetError),
}

impl From<SheetError> for ReadError {
    fn from(e: SheetError) -> Self {
        ReadError::Sheet(e)
    }
}

/// What the edges between the walls of a solid become.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SolidLinks {
    pub thickness: f64,
    /// Round bends, sharp edges to bend and sharp edges to cut open.
    pub round: usize,
    pub bent: Vec<EdgeId>,
    pub open: Vec<EdgeId>,
}

/// An edge of a wall's outline, in the order of its loop.
#[derive(Clone, Copy, Debug)]
struct Side {
    edge: EdgeId,
    /// The face on the other side of it.
    beyond: FaceId,
    link: Option<usize>,
}

/// A face of the walked skin.
struct Plate {
    face: FaceId,
    opposite: FaceId,
    sides: Vec<Vec<Side>>,
}

/// Two plates that meet, at a round bend or a sharp edge.
#[derive(Clone, Copy, Debug)]
struct Link {
    plates: [usize; 2],
    /// The edge on each of them; the same one where they meet sharply.
    edges: [EdgeId; 2],
    kind: Kind,
    length: f64,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    /// The cylinder on the walked skin.
    Round(FaceId),
    /// The angle between the normals; `ridge`: the edge points out of the
    /// material.
    Sharp { turn: f64, ridge: bool },
}

struct Reading<'a> {
    solid: &'a Solid,
    t: f64,
    beside: Vec<Vec<FaceId>>,
    plates: Vec<Plate>,
    links: Vec<Link>,
}

/// The middle of an edge.
fn halfway(solid: &Solid, e: EdgeId) -> DVec3 {
    let e = &solid.edges[e];
    e.eval(0.5 * (e.t0 + e.t1))
}

fn ends(solid: &Solid, e: EdgeId) -> [DVec3; 2] {
    let e = &solid.edges[e];
    [e.eval(e.t0), e.eval(e.t1)]
}

/// The outline of a flat face in the coordinates of `plane`; the `src` of an
/// edge is its place in the loop.
fn outline(solid: &Solid, face: FaceId, plane: &Plane) -> Option<Region> {
    let turned = solid.faces[face].plane()?.normal().dot(plane.normal()) < 0.0;
    let mut loops = Vec::new();
    for ring in &solid.faces[face].loops {
        let n = ring.len();
        let whole = |c: &Curve| match c {
            Curve::Circle(c) => Some((plane.project(c.center), c.radius)),
            _ => None,
        };
        if let ([one], true) = (ring.as_slice(), n == 1) {
            let (center, radius) = whole(&solid.edges[one.edge].curve)?;
            loops.push(Loop {
                points: circle_points(center, radius),
                kind: LoopKind::Circle { center, radius },
                src: vec![0],
                segs: Vec::new(),
            });
            continue;
        }
        let mut points = Vec::with_capacity(n);
        let mut segs = Vec::with_capacity(n);
        for ce in ring {
            points.push(plane.project(solid.vertices[solid.coedge_start(*ce)]));
            segs.push(match &solid.edges[ce.edge].curve {
                Curve::Line(_) => Seg::Line,
                Curve::Circle(c) => Seg::Arc {
                    center: plane.project(c.center),
                    radius: c.radius,
                    ccw: (c.normal().dot(plane.normal()) > 0.0) != ce.reversed,
                },
                _ => return None,
            });
        }
        let made = Loop {
            points,
            kind: LoopKind::Chain,
            src: (0..n).collect(),
            segs,
        };
        // The corners run round the material as seen from outside; seen from
        // the other side that is the other way round.
        loops.push(if turned { made.reversed() } else { made });
    }
    // The first loop is the outer one; holes run clockwise, as every region has
    // them. A circle tells no direction by its area: its points came to the left.
    for hole in loops.iter_mut().skip(1) {
        if hole.exact_area() > 0.0 {
            *hole = hole.reversed();
        }
    }
    let mut loops = loops.into_iter();
    Some(Region {
        outer: loops.next()?,
        holes: loops.collect(),
    })
}

/// The flat faces opposite each other with material between: the two, how far
/// apart, and the smaller of their areas.
fn pairs(solid: &Solid) -> Vec<([FaceId; 2], f64, f64)> {
    struct Flat {
        face: FaceId,
        plane: Plane,
        area: f64,
        inside: DVec3,
    }
    let flats: Vec<Flat> = (0..solid.faces.len())
        .filter_map(|face| {
            let plane = solid.faces[face].plane()?;
            let own = outline(solid, face, &plane)?;
            let holes: f64 = own.holes.iter().map(|h| h.exact_area().abs()).sum();
            Some(Flat {
                face,
                plane,
                area: own.outer.exact_area().abs() - holes,
                inside: inside(solid, face)?,
            })
        })
        .collect();
    let mut found = Vec::new();
    for (i, a) in flats.iter().enumerate() {
        for b in &flats[i + 1..] {
            let n = a.plane.normal();
            if n.dot(b.plane.normal()) > -1.0 + 0.5 * PARALLEL * PARALLEL {
                continue;
            }
            let apart = (a.plane.origin - b.plane.origin).dot(n);
            if apart <= LINEAR {
                continue;
            }
            // From the inside of the smaller one through to the other.
            let (small, other) = if a.area <= b.area { (a, b) } else { (b, a) };
            let through = small.inside - small.plane.normal() * apart;
            let Some(ring) = outline(solid, other.face, &other.plane) else {
                continue;
            };
            let q = other.plane.project(through);
            let holes: Vec<Vec<DVec2>> = ring.holes.iter().map(Loop::outline).collect();
            if !flat::in_outline(&ring.outer.outline(), &holes, q) {
                continue;
            }
            if point_in_solid(solid, 0.5 * (small.inside + through)) != Some(true) {
                continue;
            }
            found.push(([a.face, b.face], apart, small.area));
        }
    }
    found
}

/// The distance most of the flat skin has, by area.
fn vote(pairs: &[([FaceId; 2], f64, f64)]) -> Result<f64, ReadError> {
    let mut all: Vec<(f64, f64)> = pairs.iter().map(|p| (p.1, p.2)).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Distances that agree to 1e-4 are one: their area and their mean.
    let mut groups: Vec<(f64, f64)> = Vec::new();
    for (apart, area) in all {
        match groups.last_mut() {
            Some(g) if apart - g.0 <= 1e-4 * apart.max(1.0) => {
                g.0 = (g.0 * g.1 + apart * area) / (g.1 + area);
                g.1 += area;
            }
            _ => groups.push((apart, area)),
        }
    }
    groups.sort_by(|a, b| b.1.total_cmp(&a.1));
    match groups.as_slice() {
        [] => Err(ReadError::NoSheet),
        [first, second, ..] if second.1 > 0.9 * first.1 => Err(ReadError::Two([first.0, second.0])),
        [first, ..] => Ok(first.0),
    }
}

/// The two straight edges of a round face along its axis.
fn along_axis(solid: &Solid, face: FaceId) -> Option<[EdgeId; 2]> {
    let Surface::Cylinder(c) = &solid.faces[face].surface else {
        return None;
    };
    let edges = solid.faces[face].loops.iter().flatten().map(|ce| ce.edge);
    let straight = edges.filter(|e| {
        let [a, b] = ends(solid, *e);
        matches!(solid.edges[*e].curve, Curve::Line(_))
            && (b - a).normalize_or_zero().cross(c.frame.z).length() < PARALLEL
    });
    <[EdgeId; 2]>::try_from(straight.collect::<Vec<_>>()).ok()
}

impl<'a> Reading<'a> {
    /// Walks the skin that `base` belongs to.
    fn new(solid: &'a Solid, t: f64, base: Option<FaceId>) -> Result<Reading<'a>, ReadError> {
        let mut beside = vec![Vec::new(); solid.edges.len()];
        for (f, face) in solid.faces.iter().enumerate() {
            for ce in face.loops.iter().flatten() {
                beside[ce.edge].push(f);
            }
        }
        let near = |d: f64| (d - t).abs() <= EVEN * t;
        let mut opposite: HashMap<FaceId, FaceId> = HashMap::new();
        let mut largest: Option<(f64, FaceId)> = None;
        for (faces, apart, area) in pairs(solid) {
            if near(apart) {
                let [a, b] = faces;
                if opposite.insert(a, b).is_some() || opposite.insert(b, a).is_some() {
                    let why = "a wall has more than one face on one of its sides";
                    return Err(ReadError::Faces(vec![a, b], why));
                }
                if largest.is_none_or(|l| area > l.0 + LINEAR) {
                    largest = Some((area, a));
                }
            }
        }
        let base = match base {
            Some(f) if !opposite.contains_key(&f) => {
                let why = "the base has no face opposite it as far off as the sheet is thick";
                return Err(ReadError::Faces(vec![f], why));
            }
            Some(f) => f,
            None => largest.ok_or(ReadError::NoSheet)?.1,
        };
        let mut read = Reading {
            solid,
            t,
            beside,
            plates: Vec::new(),
            links: Vec::new(),
        };
        let mut waiting = vec![base];
        let mut at = 0;
        while let Some(&face) = waiting.get(at) {
            at += 1;
            let sides = read.sides(face);
            let own = read.plates.len();
            // Links to plates walked before are there already.
            for side in sides.iter().flatten() {
                let Some((other, edge, kind)) = read.over(face, side, &opposite) else {
                    continue;
                };
                if !waiting.contains(&other) {
                    waiting.push(other);
                }
                let known = waiting.iter().position(|f| *f == other).unwrap_or(own);
                if known >= own {
                    let [a, b] = ends(solid, side.edge);
                    read.links.push(Link {
                        plates: [own, known],
                        edges: [side.edge, edge],
                        kind,
                        length: a.distance(b),
                    });
                }
            }
            read.plates.push(Plate {
                face,
                opposite: opposite[&face],
                sides,
            });
        }
        for (i, link) in read.links.iter().enumerate() {
            for k in 0..2 {
                let sides = read.plates[link.plates[k]].sides.iter_mut().flatten();
                for side in sides.filter(|s| s.edge == link.edges[k]) {
                    side.link = Some(i);
                }
            }
        }
        read.account()?;
        Ok(read)
    }

    fn sides(&self, face: FaceId) -> Vec<Vec<Side>> {
        let one = |edge: EdgeId| Side {
            edge,
            beyond: (self.beside[edge].iter().copied())
                .find(|f| *f != face)
                .unwrap_or(face),
            link: None,
        };
        let loops = self.solid.faces[face].loops.iter();
        loops
            .map(|l| l.iter().map(|ce| one(ce.edge)).collect())
            .collect()
    }

    /// The plate that `face` goes on into over one of its edges, and the edge
    /// it is reached at.
    fn over(
        &self,
        face: FaceId,
        side: &Side,
        opposite: &HashMap<FaceId, FaceId>,
    ) -> Option<(FaceId, EdgeId, Kind)> {
        let solid = self.solid;
        if !matches!(solid.edges[side.edge].curve, Curve::Line(_)) {
            return None;
        }
        let beyond = side.beyond;
        if opposite.contains_key(&beyond) {
            let (n, m) = (
                solid.faces[face].plane()?.normal(),
                solid.faces[beyond].plane()?.normal(),
            );
            // Into the other face, square to the edge: above the plane of this
            // one, and the edge is a valley.
            let mid = halfway(solid, side.edge);
            let into = inside(solid, beyond)? - mid;
            let ridge = into.dot(n) < 0.0;
            return Some((
                beyond,
                side.edge,
                Kind::Sharp {
                    turn: n.angle_between(m),
                    ridge,
                },
            ));
        }
        // A round face, tangent to this one, with another wall behind it.
        let pair = along_axis(solid, beyond)?;
        let far = match pair {
            [a, b] if a == side.edge => b,
            [a, b] if b == side.edge => a,
            _ => return None,
        };
        let tangent = |f: FaceId, e: EdgeId| {
            let n = solid.faces[f].plane().map(|p| p.normal());
            let round = &solid.faces[beyond];
            let m = round.normal(round.surface.project(halfway(solid, e)));
            n.is_some_and(|n| n.dot(m) > 1.0 - PARALLEL)
        };
        let other = *self.beside[far].iter().find(|f| **f != beyond)?;
        let round =
            tangent(face, side.edge) && opposite.contains_key(&other) && tangent(other, far);
        round.then_some((other, far, Kind::Round(beyond)))
    }

    /// The radius of a round face of the skin and whether it is the inner one
    /// of its bend.
    fn round(&self, face: FaceId) -> Option<(f64, bool)> {
        match &self.solid.faces[face].surface {
            // Out of the material towards the axis: the inner side.
            Surface::Cylinder(c) => Some((c.radius, self.solid.faces[face].reversed)),
            _ => None,
        }
    }

    /// The face opposite the round face `face` of the skin.
    fn round_opposite(&self, face: FaceId) -> Option<FaceId> {
        let Surface::Cylinder(c) = &self.solid.faces[face].surface else {
            return None;
        };
        let (r, inner) = self.round(face)?;
        let wanted = if inner { r + self.t } else { r - self.t };
        let z = c.frame.z;
        let middle = |f: FaceId| {
            let all: Vec<DVec3> = (self.solid.faces[f].loops.iter().flatten())
                .map(|ce| halfway(self.solid, ce.edge))
                .collect();
            all.iter().sum::<DVec3>() / all.len().max(1) as f64
        };
        let here = middle(face);
        let on = |f: &FaceId| match &self.solid.faces[*f].surface {
            Surface::Cylinder(d) => {
                d.frame.z.cross(z).length() < PARALLEL
                    && (d.frame.origin - c.frame.origin).cross(z).length() <= EVEN * self.t
                    && (d.radius - wanted).abs() <= EVEN * self.t
                    && self.solid.faces[*f].reversed != inner
            }
            _ => false,
        };
        // Several bends may stand on one line.
        (0..self.solid.faces.len()).filter(on).min_by(|a, b| {
            let off = |f: &FaceId| middle(*f).distance(here);
            off(a).total_cmp(&off(b))
        })
    }

    /// Accounts for every face: the walked skin, the one opposite, and rims
    /// that stand square on a wall and touch both.
    fn account(&self) -> Result<(), ReadError> {
        let solid = self.solid;
        let mut known = vec![false; solid.faces.len()];
        let mut skins = [Vec::new(), Vec::new()];
        for p in &self.plates {
            skins[0].push(p.face);
            skins[1].push(p.opposite);
        }
        for link in &self.links {
            if let Kind::Round(f) = link.kind {
                let Some(other) = self.round_opposite(f) else {
                    let why = "a round face has none behind it as far off as the sheet is thick";
                    return Err(ReadError::Faces(vec![f], why));
                };
                skins[0].push(f);
                skins[1].push(other);
            }
        }
        if skins[0].iter().any(|f| skins[1].contains(f)) {
            let faces = skins[0].iter().filter(|f| skins[1].contains(f));
            return Err(ReadError::Ring(faces.copied().collect()));
        }
        for f in skins.iter().flatten() {
            known[*f] = true;
        }
        let touches = |f: FaceId, skin: &[FaceId]| {
            let edges = solid.faces[f].loops.iter().flatten();
            edges
                .flat_map(|ce| &self.beside[ce.edge])
                .any(|g| skin.contains(g))
        };
        let mut slanted = Vec::new();
        for p in &self.plates {
            let n = match solid.faces[p.face].plane() {
                Some(plane) => plane.normal(),
                None => continue,
            };
            for side in p.sides.iter().flatten().filter(|s| s.link.is_none()) {
                let f = side.beyond;
                if known[f] {
                    continue;
                }
                let face = &solid.faces[f];
                let m = face.normal(face.surface.project(halfway(solid, side.edge)));
                if m.dot(n).abs() > PARALLEL {
                    slanted.push(f);
                } else if touches(f, &skins[1]) {
                    known[f] = true;
                }
            }
        }
        if !slanted.is_empty() {
            let why = "a rim does not stand square on its wall";
            return Err(ReadError::Faces(slanted, why));
        }
        // The ends of round bends touch both skins and lie across the axis.
        for (f, held) in known.iter_mut().enumerate() {
            if !*held && solid.faces[f].plane().is_some() {
                let round = |g: &FaceId| self.round(*g).is_some();
                let bends = |skin: &[FaceId]| -> Vec<FaceId> {
                    skin.iter().copied().filter(|g| round(g)).collect()
                };
                *held = touches(f, &bends(&skins[0])) && touches(f, &bends(&skins[1]));
            }
        }
        let left: Vec<FaceId> = (0..known.len()).filter(|f| !known[*f]).collect();
        if !left.is_empty() {
            let why = "these faces are neither wall nor bend nor rim";
            return Err(ReadError::Faces(left, why));
        }
        Ok(())
    }

    /// Which links the sheet stays joined at: all round ones, and of the sharp
    /// ones not in `open` the longest first, until every plate hangs on one
    /// tree.
    fn tree(&self, open: &[EdgeId]) -> Result<Vec<bool>, ReadError> {
        let mut group: Vec<usize> = (0..self.plates.len()).collect();
        let mut kept = vec![false; self.links.len()];
        let mut order: Vec<usize> = (0..self.links.len()).collect();
        let round = |i: usize| matches!(self.links[i].kind, Kind::Round(_));
        order.sort_by(|a, b| {
            let (p, q) = (&self.links[*a], &self.links[*b]);
            (round(*b).cmp(&round(*a))).then(q.length.total_cmp(&p.length))
        });
        for i in order {
            let link = &self.links[i];
            if !round(i) && self.is_picked(link, open) {
                continue;
            }
            let [a, b] = link.plates.map(|p| group[p]);
            if a == b {
                if round(i) {
                    let faces = link.plates.map(|p| self.plates[p].face);
                    return Err(ReadError::Ring(faces.to_vec()));
                }
                continue;
            }
            kept[i] = true;
            for g in &mut group {
                if *g == b {
                    *g = a;
                }
            }
        }
        if group.iter().any(|g| *g != group[0]) {
            let lost = (0..group.len()).filter(|p| group[*p] != group[0]);
            let faces = lost.map(|p| self.plates[p].face).collect();
            let why = "the edges to open part the sheet in pieces";
            return Err(ReadError::Faces(faces, why));
        }
        Ok(kept)
    }

    /// Is the link one of the edges `open`? They may be picked on the other
    /// skin: then the picked edge joins the two faces opposite.
    fn is_picked(&self, link: &Link, open: &[EdgeId]) -> bool {
        let behind = link.plates.map(|p| self.plates[p].opposite);
        open.iter()
            .any(|e| link.edges.contains(e) || behind.iter().all(|f| self.beside[*e].contains(f)))
    }
}

/// How far an edge of a wall goes back so that the bend or the opening at it
/// has room.
fn back(link: &Link, kept: bool, spec: &ReadSpec, t: f64) -> f64 {
    let Kind::Sharp { turn, ridge } = link.kind else {
        return 0.0;
    };
    let half = 0.5 * turn;
    // From the line where the inner faces meet.
    let from_inner = match kept {
        true => spec.radius * half.tan(),
        false => 0.5 * spec.gap / half.cos(),
    };
    from_inner + if ridge { t * half.tan() } else { 0.0 }
}

/// The outline of a wall with its edges moved in by `by`, each as long as its
/// neighbours then leave it.
fn shrunk(outer: &Loop, by: &[f64], face: FaceId) -> Result<Loop, ReadError> {
    if by.iter().all(|d| *d == 0.0) {
        return Ok(outer.clone());
    }
    let refuse = |why| ReadError::Faces(vec![face], why);
    let n = outer.points.len();
    let line = |i: usize| {
        let (a, b) = (outer.points[i], outer.points[(i + 1) % n]);
        let way = (b - a).normalize_or_zero();
        (a + way.perp() * by[outer.src[i]], way)
    };
    let mut points = Vec::with_capacity(n);
    for i in 0..n {
        let h = (i + n - 1) % n;
        if by[outer.src[h]] == 0.0 && by[outer.src[i]] == 0.0 {
            points.push(outer.points[i]);
            continue;
        }
        if outer.segs[h] != Seg::Line || outer.segs[i] != Seg::Line {
            return Err(refuse("a round corner runs into a sharp edge to bend"));
        }
        let ((p, u), (q, v)) = (line(h), line(i));
        let turn = u.perp_dot(v);
        if turn.abs() < PARALLEL {
            return Err(refuse("an edge to bend runs on in line with another edge"));
        }
        points.push(p + u * ((q - p).perp_dot(v) / turn));
    }
    let made = Loop {
        points,
        ..outer.clone()
    };
    for i in 0..n {
        let now = made.points[(i + 1) % n] - made.points[i];
        if made.segs[i] == Seg::Line && now.dot(line(i).1) <= LINEAR {
            return Err(refuse("a wall is too narrow for the bends beside it"));
        }
    }
    Ok(made)
}

/// The edges between the walls of `solid`, and which of them would be bent and
/// which cut open.
pub fn solid_links(
    solid: &Solid,
    base: Option<FaceId>,
    open: &[EdgeId],
) -> Result<SolidLinks, ReadError> {
    let thickness = vote(&pairs(solid))?;
    let read = Reading::new(solid, thickness, base)?;
    let kept = read.tree(open)?;
    let mut out = SolidLinks {
        thickness,
        ..SolidLinks::default()
    };
    for (link, kept) in read.links.iter().zip(kept) {
        match (link.kind, kept) {
            (Kind::Round(_), _) => out.round += 1,
            (_, true) => out.bent.push(link.edges[0]),
            (_, false) => out.open.push(link.edges[0]),
        }
    }
    Ok(out)
}

/// The solid as a sheet of the thickness of `params`. Beside the plate, for
/// every wall the face of the solid it was read from.
pub fn read_solid(
    solid: &Solid,
    spec: &ReadSpec,
    params: &SheetParams,
) -> Result<(super::Plate, Vec<FaceId>), ReadError> {
    params.validate()?;
    let t = params.thickness;
    if solid.lumps.len() != 1 {
        return Err(ReadError::Sheet(SheetError::Refused(
            "the body holds several pieces; a sheet is one",
        )));
    }
    let found = vote(&pairs(solid))?;
    if (found - t).abs() > EVEN * t {
        return Err(ReadError::Thickness(found));
    }
    let read = Reading::new(solid, t, spec.base)?;
    let kept = read.tree(&spec.open)?;
    let sharp = read
        .links
        .iter()
        .any(|l| matches!(l.kind, Kind::Sharp { .. }));

    // The base looks into the material, which lies above its plane then.
    let first = &read.plates[0];
    let lost = |f: FaceId| {
        ReadError::Faces(
            vec![f],
            "an outline holds a curve that is neither line nor arc",
        )
    };
    let base = solid.faces[first.face]
        .plane()
        .ok_or_else(|| lost(first.face))?;
    let base = Plane {
        origin: base.origin,
        x: base.x,
        y: -base.y,
    };
    let shape = |plate: usize, plane: &Plane| -> Result<Region, ReadError> {
        let p = &read.plates[plate];
        let mut region = outline(solid, p.face, plane).ok_or_else(|| lost(p.face))?;
        if p.sides[1..].iter().flatten().any(|s| s.link.is_some()) {
            let why = "a wall stands on the rim of an opening";
            return Err(ReadError::Faces(vec![p.face], why));
        }
        let by: Vec<f64> = (p.sides[0].iter())
            .map(|s| {
                s.link
                    .map_or(0.0, |l| back(&read.links[l], kept[l], spec, t))
            })
            .collect();
        region.outer = shrunk(&region.outer, &by, p.face)?;
        Ok(region)
    };
    let mut part = plate_records(&base, shape(0, &base)?, params, MaterialSide::Positive)?;
    let mut faces = vec![first.face];
    // The wall each plate became.
    let mut wall = vec![None; read.plates.len()];
    wall[0] = Some(0);
    let mut waiting = vec![0];
    let mut next = 0;
    while let Some(&plate) = waiting.get(next) {
        next += 1;
        for (l, link) in read.links.iter().enumerate().filter(|(l, _)| kept[*l]) {
            let [a, b] = link.plates;
            let (here, there) = match plate {
                p if p == a => (0, b),
                p if p == b => (1, a),
                _ => continue,
            };
            if wall[there].is_some() {
                continue;
            }
            let parent = wall[plate].unwrap_or(0);
            let bend = stand(&read, &mut part, spec, l, here, parent, &shape)?;
            wall[there] = Some(bend);
            faces.push(read.plates[there].face);
            waiting.push(there);
        }
    }
    // Every edge of a wall is told apart by its number.
    for w in &mut part.walls {
        let mut next = w.region.outer.src.len();
        for hole in &mut w.region.holes {
            for src in &mut hole.src {
                *src += next;
            }
            next += hole.src.len();
        }
    }
    let made = part.solid()?;
    // With round bends only it has to be the same solid again.
    if !sharp {
        let volume = |s: &Solid| crate::measure::solid_properties(s).map(|p| p.volume);
        let same = match (volume(solid), volume(&made)) {
            // A read sheet may be a little thicker than the part says.
            (Some(a), Some(b)) => (a * t / found - b).abs() <= 2e-5 * a.abs(),
            _ => false,
        };
        if !same {
            let round = read.links.iter().filter_map(|l| match l.kind {
                Kind::Round(f) => Some(f),
                Kind::Sharp { .. } => None,
            });
            let why = "a bend is no plain round strip: something is cut out of it";
            return Err(ReadError::Faces(round.collect(), why));
        }
    }
    Ok((super::Plate { part, solid: made }, faces))
}

/// The wall behind link `l`, seen from its end `here` on wall `parent`, and its
/// bend.
fn stand(
    read: &Reading,
    part: &mut SheetPart,
    spec: &ReadSpec,
    l: usize,
    here: usize,
    parent: usize,
    shape: &dyn Fn(usize, &Plane) -> Result<Region, ReadError>,
) -> Result<usize, ReadError> {
    let solid = read.solid;
    let t = part.params.thickness;
    let link = &read.links[l];
    let there = link.plates[1 - here];
    let face = read.plates[link.plates[here]].face;
    let refuse = |why| ReadError::Faces(vec![face, read.plates[there].face], why);
    // The place of the edge in the outline of a plate, as its loop has it.
    let place = |plate: usize, edge: EdgeId, region: &Region| {
        let at = read.plates[plate].sides[0]
            .iter()
            .position(|s| s.edge == edge)?;
        region.outer.src.iter().position(|s| *s == at)
    };
    let missing = || refuse("the edge between two walls is not found on both");
    let edge = place(
        link.plates[here],
        link.edges[here],
        &part.walls[parent].region,
    );
    let edge = edge.ok_or_else(missing)?;
    let points = &part.walls[parent].region.outer.points;
    let foot = [points[edge], points[(edge + 1) % points.len()]];
    // The walked skin is the bottom of the sheet: round its inner side the
    // sheet turns down.
    let (radius, down, turn) = match link.kind {
        Kind::Round(f) => {
            let (r, inner) = read.round(f).ok_or_else(missing)?;
            (if inner { r } else { r - t }, inner, None)
        }
        Kind::Sharp { turn, ridge } => (spec.radius, !ridge, Some(turn)),
    };
    if radius.is_nan() || radius <= LINEAR {
        return Err(refuse("a bend has no inner radius"));
    }
    let child = part.walls.len();
    let mut bend = BendRecord {
        parent,
        edge,
        child,
        child_edge: 0,
        edge_points: foot,
        axis_origin: DVec3::ZERO,
        axis_dir: DVec3::ZERO,
        radius,
        thickness: t,
        k: 0.0,
        // Wide enough to look for the other end past half a turn.
        angle: 2.0 * PI - 0.02,
        side: match down {
            true => BendSide::Negative,
            false => BendSide::Positive,
        },
        cuts: Vec::new(),
    };
    let frame = BendFrame::new(&part.walls[parent], &bend, part.offset);
    bend.angle = match turn {
        Some(turn) => turn,
        None => frame.locate(halfway(solid, link.edges[1 - here])).0,
    };
    if !(PARALLEL..2.0 * PI - 0.02).contains(&bend.angle) {
        return Err(refuse("the angle of a bend cannot be told"));
    }
    let k = (spec.k)(radius, bend.angle).ok_or(ReadError::Sheet(SheetError::Refused(
        "a bend has no K factor",
    )))?;
    bend.k = k.value(radius, t);
    let frame = BendFrame::new(&part.walls[parent], &bend, part.offset);
    bend.axis_origin = frame.origin + frame.n * frame.za;
    bend.axis_dir = frame.e;
    let mut plane = frame.child_plane();
    let mut region = shape(there, &plane)?;
    let child_edge = place(there, link.edges[1 - here], &region).ok_or_else(missing)?;
    bend.child_edge = child_edge;
    // The bend is as long as both walls have in common.
    let own = &region.outer.points;
    let far = [own[child_edge], own[(child_edge + 1) % own.len()]];
    if far.iter().any(|p| p.x.abs() > 2.0 * EVEN * t) {
        return Err(refuse("a wall does not begin where its bend ends"));
    }
    let length = foot[0].distance(foot[1]);
    let (lo, hi) = (
        far[0].y.min(far[1].y).max(0.0),
        far[0].y.max(far[1].y).min(length),
    );
    if hi - lo <= LINEAR {
        return Err(refuse("two walls have nothing of their edge in common"));
    }
    let way = (foot[1] - foot[0]) / length;
    if lo > LINEAR || hi < length - LINEAR {
        bend.edge_points = [foot[0] + way * lo, foot[0] + way * hi];
        let frame = BendFrame::new(&part.walls[parent], &bend, part.offset);
        bend.axis_origin = frame.origin + frame.n * frame.za;
        // The wall is told from where its bend begins.
        plane = frame.child_plane();
        region = shape(there, &plane)?;
    }
    part.walls.push(plain(plane, region));
    part.bends.push(bend);
    Ok(child)
}

fn plain(plane: Plane, region: Region) -> Wall {
    Wall {
        plane,
        region,
        cuts: Vec::new(),
        stamps: Vec::new(),
        marks: Vec::new(),
    }
}
