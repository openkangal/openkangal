// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillet and chamfer along a closed chain of general edges
//! (docs/design/fillet-general.md).
//!
//! A *chain* is a closed loop of edges between the same two faces `A` (using
//! the edges forward) and `B` (using them reversed) whose curves are not
//! lines or circles: the ellipse where a tilted boss meets a plane, the
//! intersection curve of two cylinders. At its vertices only seams of `A` or
//! `B` may end, and the chain must be tangent-continuous there.
//!
//! The result is made by direct surgery, not by booleans:
//!
//! 1. exact sections are sampled along the chain in the planes normal to
//!    it: the rolling-ball arc (centre at distance `r` from both faces) or
//!    the chamfer segment (points at chord distance `d` from the edge on
//!    each face);
//! 2. the sections are skinned into a [`SweepSurface`], refined until every
//!    check section between two samples lies within `FIT` of it;
//! 3. the chain edges are replaced in `A` and `B` by the boundary rows of
//!    that surface (the contact curves), split where seams of `A` or `B`
//!    cross them; those seams are shortened to the crossing;
//! 4. the new face (one loop: contact on `A`, a seam section, contact on
//!    `B`, the seam back) is added, unused vertices and edges dropped, and
//!    the result checked.
//!
//! The fillet must fit: no other edge of the solid may come nearer to the
//! chain than the section reaches at that place.

use super::fit::{fit, fits, no_ball};
use super::{LawKind, RadiusLaw};
use crate::brep::{CoEdge, EdgeId, Face, FaceId, Solid, VertexId};
use crate::check::{check_solid, Defect};
use crate::curve::{nearest_periodic, Curve, Line};
use crate::surface::Surface;
use crate::tol;
use glam::{DMat3, DVec3};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Largest distance between a check section and the fitted surface.
pub(super) const FIT: f64 = 2e-8;
/// Most samples along one chain.
pub(super) const MAX_SAMPLES: usize = 20_000;

/// What is swept along the chain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    /// The rolling-ball arc of this radius.
    Fillet(f64),
    /// The segment from the point of face `first` (0: `a`, 1: `b`) at chord
    /// distance `length` from the edge to the other face.
    Chamfer {
        first: usize,
        length: f64,
        other: ChamferEnd,
    },
}

/// Where a chamfer section ends on its second face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ChamferEnd {
    /// At this chord distance from the edge.
    Length(f64),
    /// Where the line at this angle (radians) to the first face's chord
    /// meets the face.
    Angle(f64),
}

/// Why a chain cannot be filleted or chamfered.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum GeneralError {
    Unsupported(&'static str),
    DoesNotFit(Vec<FaceId>),
    Invalid(Vec<Defect>),
}

/// A closed chain of general edges. Each side is one face (`a`, `b`) or
/// several faces meeting smoothly at edges that end on the chain (the
/// halves of a lofted bottle: docs/design/fillet-general.md §8).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Chain {
    /// In the chain's direction: the direction the side-0 face of each
    /// edge runs along it.
    pub edges: Vec<EdgeId>,
    /// The faces of the first edge: side 0 (using it forward) and side 1.
    pub a: FaceId,
    pub b: FaceId,
    /// Per edge, its face on side 0 and on side 1.
    pub sides: [Vec<FaceId>; 2],
    /// Per edge, whether it runs along the chain (its own direction).
    pub forward: Vec<bool>,
    /// Whether the chain closes on itself (else it ends at the start of
    /// its first edge and the end of its last).
    pub closed: bool,
}

impl Chain {
    /// Every face of a side, each once.
    pub fn side_faces(&self, side: usize) -> Vec<FaceId> {
        let mut v = self.sides[side].clone();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Whether face `f` is on side `side`.
    pub fn on_side(&self, side: usize, f: FaceId) -> bool {
        self.sides[side].contains(&f)
    }

    /// The chain vertex where edge `i` begins (in the chain's direction);
    /// `i` = the number of edges: where the last one ends.
    pub fn vertex(&self, solid: &Solid, i: usize) -> VertexId {
        let k = self.edges.len();
        if i >= k {
            let e = &solid.edges[self.edges[k - 1]];
            return if self.forward[k - 1] { e.end } else { e.start };
        }
        let e = &solid.edges[self.edges[i]];
        if self.forward[i] {
            e.start
        } else {
            e.end
        }
    }

    /// Every face of both sides, each once.
    pub fn faces(&self) -> Vec<FaceId> {
        let mut v = self.side_faces(0);
        v.extend(self.side_faces(1));
        v.sort_unstable();
        v.dedup();
        v
    }
}

/// Whether the curve of `e` needs the general method (not a line or a
/// circle).
pub(crate) fn is_general(solid: &Solid, e: EdgeId) -> bool {
    !matches!(solid.edges[e].curve, Curve::Line(_) | Curve::Circle(_))
}

pub(super) fn uses(solid: &Solid, e: EdgeId) -> Vec<(FaceId, bool)> {
    let mut out = Vec::new();
    for (f, face) in solid.faces.iter().enumerate() {
        for ce in face.loops.iter().flatten() {
            if ce.edge == e {
                out.push((f, ce.reversed));
            }
        }
    }
    out
}

pub(super) fn out_dir(solid: &Solid, e: EdgeId, v: VertexId) -> DVec3 {
    let edge = &solid.edges[e];
    if edge.start == v {
        edge.curve.d1(edge.t0).normalize_or_zero()
    } else {
        -edge.curve.d1(edge.t1).normalize_or_zero()
    }
}

/// The closed chain through edge `e`. Along it a side may change face
/// where the two faces meet smoothly at an edge ending on the chain.
pub(crate) fn chain_of(solid: &Solid, e: EdgeId) -> Result<Chain, &'static str> {
    chain_through(solid, e, false)
}

/// The chain through edge `e`: its tangent continuations along the same
/// two sides (each one face, or faces meeting smoothly at edges that end
/// on the chain). With `open`, a chain that does not close ends where no
/// edge goes on tangentially; else that is refused.
pub(crate) fn chain_through(solid: &Solid, e: EdgeId, open: bool) -> Result<Chain, &'static str> {
    let u = uses(solid, e);
    if solid.edges[e].seam || u.len() != 2 || u[0].0 == u[1].0 || u[0].1 == u[1].1 {
        return Err("the edge is not between two faces");
    }
    let (a, b) = if u[0].1 {
        (u[1].0, u[0].0)
    } else {
        (u[0].0, u[1].0)
    };
    // The faces of `g` walked along its own direction (`fwd`) or against
    // it: side 0 runs along the walk, side 1 against it.
    let faces_of = |g: EdgeId, fwd: bool| -> Option<(FaceId, FaceId)> {
        let w = uses(solid, g);
        if solid.edges[g].seam || w.len() != 2 || w[0].0 == w[1].0 || w[0].1 == w[1].1 {
            return None;
        }
        let along = w.iter().find(|x| x.1 != fwd)?.0;
        let against = w.iter().find(|x| x.1 == fwd)?.0;
        Some((along, against))
    };
    let touches = |g: EdgeId, v: VertexId| solid.edges[g].start == v || solid.edges[g].end == v;
    let smooth = |f: FaceId, g: FaceId, v: VertexId| f == g || junction(solid, f, g, v).is_some();
    // Walks from `at`, the far end of `first` walked along `fwd0` with
    // sides `(fa, fb)`, until the walk returns to `stop` or no edge goes
    // on: the edges after `first`, their directions and sides, and whether
    // it returned.
    type Step = (EdgeId, bool, FaceId, FaceId);
    let walk = |first: EdgeId,
                fa: FaceId,
                fb: FaceId,
                mut at: VertexId,
                stop: VertexId,
                seen: &[EdgeId]|
     -> Result<(Vec<Step>, bool), &'static str> {
        let mut steps: Vec<Step> = Vec::new();
        let (mut prev, mut pa, mut pb) = (first, fa, fb);
        while at != stop {
            let arrive = out_dir(solid, prev, at);
            let next: Vec<Step> = (0..solid.edges.len())
                .filter(|g| !seen.contains(g) && *g != first && steps.iter().all(|x| x.0 != *g))
                .filter_map(|g| {
                    let fwd = if solid.edges[g].start == at {
                        true
                    } else if solid.edges[g].end == at {
                        false
                    } else {
                        return None;
                    };
                    let (fa, fb) = faces_of(g, fwd)?;
                    let tangent = (out_dir(solid, g, at) + arrive).length() <= 1e-6;
                    (smooth(pa, fa, at) && smooth(pb, fb, at) && (!open || tangent))
                        .then_some((g, fwd, fa, fb))
                })
                .collect();
            if next.is_empty() {
                if open {
                    return Ok((steps, false));
                }
                return Err("the curve is open: it ends where its two faces stop (the edge where a drafted flat meets a cone, a boss root running off the plate); along a curve that is not a line or a circle only one closed chain between two faces can be filleted or chamfered yet");
            }
            if next.len() != 1 {
                return Err("the edges along this curve do not form one closed chain between two faces (fillet or chamfer the whole loop)");
            }
            let (g, fwd, fa, fb) = next[0];
            steps.push(next[0]);
            (prev, pa, pb) = (g, fa, fb);
            at = if fwd {
                solid.edges[g].end
            } else {
                solid.edges[g].start
            };
        }
        Ok((steps, true))
    };
    let start = solid.edges[e].start;
    let (ahead, closed) = walk(e, a, b, solid.edges[e].end, start, &[])?;
    let mut edges = vec![e];
    let mut forward = vec![true];
    let mut sides = [vec![a], vec![b]];
    if !closed {
        // Back from the start: walked the other way, the sides swap.
        let seen: Vec<EdgeId> = ahead.iter().map(|x| x.0).collect();
        let stop = if let Some(&(g, fwd, _, _)) = ahead.last() {
            if fwd {
                solid.edges[g].end
            } else {
                solid.edges[g].start
            }
        } else {
            solid.edges[e].end
        };
        let (back, _) = walk(e, b, a, start, stop, &seen)?;
        for &(g, fwd, fa, fb) in &back {
            edges.insert(0, g);
            forward.insert(0, !fwd);
            sides[0].insert(0, fb);
            sides[1].insert(0, fa);
        }
    }
    for &(g, fwd, fa, fb) in &ahead {
        edges.push(g);
        forward.push(fwd);
        sides[0].push(fa);
        sides[1].push(fb);
    }
    let k = edges.len();
    if closed
        && !(smooth(sides[0][k - 1], sides[0][0], start)
            && smooth(sides[1][k - 1], sides[1][0], start))
    {
        return Err("the edges along this curve do not form one closed chain between two faces (fillet or chamfer the whole loop)");
    }
    let chain = Chain {
        edges,
        a: sides[0][0],
        b: sides[1][0],
        sides,
        forward,
        closed,
    };
    // Only seams of the chain's faces and the edges where a side changes
    // face may end at the chain's inner vertices, and the chain is smooth
    // there.
    let inner = if closed { 0..k } else { 1..k };
    for i in inner {
        let f = chain.edges[i];
        let v = chain.vertex(solid, i);
        let j = (i + k - 1) % k;
        let prev = chain.edges[j];
        if k > 1 && (out_dir(solid, f, v) + out_dir(solid, prev, v)).length() > 1e-6 {
            return Err("the chain of edges has a corner");
        }
        let near = [
            chain.sides[0][i],
            chain.sides[0][j],
            chain.sides[1][i],
            chain.sides[1][j],
        ];
        let changes: Vec<EdgeId> = (0..2)
            .filter(|&side| chain.sides[side][i] != chain.sides[side][j])
            .filter_map(|side| junction(solid, chain.sides[side][j], chain.sides[side][i], v))
            .collect();
        for (g, other) in solid.edges.iter().enumerate() {
            if chain.edges.contains(&g) || !touches(g, v) || changes.contains(&g) {
                continue;
            }
            let mut faces = solid.edge_faces(g);
            faces.dedup();
            if !(other.seam && faces.len() == 1 && near.contains(&faces[0])) {
                return Err("another edge ends on the chain (only seams of its two faces may)");
            }
        }
    }
    Ok(chain)
}

/// The edge at vertex `v` where faces `f` and `g` meet smoothly (their
/// normals agree at `v`): where a side of a chain changes face.
pub(crate) fn junction(solid: &Solid, f: FaceId, g: FaceId, v: VertexId) -> Option<EdgeId> {
    let p = solid.vertices[v];
    let mut want = [f, g];
    want.sort_unstable();
    (0..solid.edges.len()).find(|&o| {
        let e = &solid.edges[o];
        if e.seam || (e.start != v && e.end != v) {
            return false;
        }
        let mut fs = solid.edge_faces(o);
        fs.sort_unstable();
        fs.dedup();
        fs[..] == want[..]
            && foot(&solid.faces[f], p).1.dot(foot(&solid.faces[g], p).1) > 1.0 - 1e-6
    })
}

/// Why the edge's loop cannot be filleted when a side of it is several
/// faces meeting smoothly (`smooth_junction`).
pub(crate) const SMOOTH_JUNCTION: &str = "the edge is part of a closed loop along which the faces change smoothly (a side made of tangent faces: a tube of two half faces, a body of a cylinder, a corner round and a cone); filleting such a loop is not supported yet";

/// Whether `e` lies on a closed, tangent-continuous loop of edges whose faces
/// change along it only across smooth edges (the two faces of the edge ending
/// there are tangent at the vertex), on more than two faces: the junction of a
/// spout with a body of a cylinder, a corner round and a cone. Neither a chain
/// between two faces nor a root loop.
pub(crate) fn smooth_junction(solid: &Solid, e: EdgeId) -> bool {
    let normal = |f: FaceId, p: DVec3| foot(&solid.faces[f], p).1;
    let smooth = |g: EdgeId, v: VertexId| {
        let mut fs = solid.edge_faces(g);
        fs.dedup();
        match fs[..] {
            [_] => solid.edges[g].seam,
            [a, b] => {
                let p = solid.vertices[v];
                normal(a, p).dot(normal(b, p)) > 1.0 - 1e-6
            }
            _ => false,
        }
    };
    let between = |g: EdgeId| {
        let mut fs = solid.edge_faces(g);
        fs.dedup();
        !solid.edges[g].seam && fs.len() == 2
    };
    if !between(e) {
        return false;
    }
    let mut faces: Vec<FaceId> = solid.edge_faces(e);
    let (mut prev, start) = (e, solid.edges[e].start);
    let mut at = solid.edges[e].end;
    let mut seen = vec![e];
    while at != start {
        let at_v: Vec<EdgeId> = (0..solid.edges.len())
            .filter(|&g| g != prev && (solid.edges[g].start == at || solid.edges[g].end == at))
            .collect();
        let d = out_dir(solid, prev, at);
        let next: Vec<EdgeId> = at_v
            .iter()
            .copied()
            // The faces' own tangency (`smooth`) bends the loop as much.
            .filter(|&g| between(g) && (out_dir(solid, g, at) + d).length() <= 1e-3)
            .collect();
        let [g] = next[..] else {
            return false;
        };
        if seen.contains(&g) || at_v.iter().any(|&o| o != g && !smooth(o, at)) {
            return false;
        }
        faces.extend(solid.edge_faces(g));
        at = if solid.edges[g].start == at {
            solid.edges[g].end
        } else {
            solid.edges[g].start
        };
        seen.push(g);
        prev = g;
    }
    // The vertex the walk started from.
    let at_v = (0..solid.edges.len()).filter(|&g| {
        g != e && g != prev && (solid.edges[g].start == at || solid.edges[g].end == at)
    });
    if !at_v.into_iter().all(|o| smooth(o, at)) {
        return false;
    }
    faces.sort_unstable();
    faces.dedup();
    faces.len() > 2
}

/// The chain of `input` found again in `current` (an earlier step may have
/// renumbered the edges): by the positions of its first edge.
pub(crate) fn locate(input: &Solid, chain: &Chain, current: &Solid) -> Option<Chain> {
    let e = &input.edges[chain.edges[0]];
    let (p0, p1) = (input.vertices[e.start], input.vertices[e.end]);
    let pm = e.eval(0.5 * (e.t0 + e.t1));
    let found = current.edges.iter().position(|f| {
        current.vertices[f.start].distance(p0) <= 1e-9
            && current.vertices[f.end].distance(p1) <= 1e-9
            && f.eval(0.5 * (f.t0 + f.t1)).distance(pm) <= 1e-7
    })?;
    let c = chain_through(current, found, !chain.closed).ok()?;
    (c.edges.len() == chain.edges.len()).then_some(c)
}

/// One exact section.
#[derive(Clone, Copy, Debug)]
pub(super) struct Section {
    /// The chain point.
    pub q: DVec3,
    /// Contact on `a`, middle control point, contact on `b`.
    pub pts: [DVec3; 3],
    pub w: f64,
    /// How far the section reaches from the chain point.
    pub reach: f64,
}

/// Foot point and outward normal of face `f` nearest `p`.
pub(crate) fn foot(f: &Face, p: DVec3) -> (DVec3, DVec3) {
    let uv = f.surface.project(p);
    (f.surface.eval(uv), f.normal(uv))
}

/// [`foot`], with an open spline wall carried straight on past its ends
/// (its neighbour may lean, so that the ball touches the wall beyond it).
pub(super) fn foot_beyond(f: &Face, p: DVec3) -> (DVec3, DVec3) {
    let uv = f.surface.project(p);
    let (q, n) = (f.surface.eval(uv), f.normal(uv));
    let Surface::Extrusion(wall) = &f.surface else {
        return (q, n);
    };
    let [a, b] = wall.domain();
    // The nearest point may stop a rounding short of the end.
    let end = 1e-9 * (b - a);
    let out = if wall.period().is_some() {
        return (q, n);
    } else if uv.x <= a + end {
        -wall.d1(a).normalize_or_zero()
    } else if uv.x >= b - end {
        wall.d1(b).normalize_or_zero()
    } else {
        return (q, n);
    };
    (q + out * (p - q).dot(out).max(0.0), n)
}

/// The rolling-ball section of radius `r` between faces `fa` and `fb` in the
/// plane through `q` normal to `t` (`q` on both surfaces): the ball's centre
/// lies at distance `r` from both, on the outer side of both for a concave
/// edge, on the inner side for a convex one.
pub(super) fn ball(
    fa: &Face,
    fb: &Face,
    q: DVec3,
    t: DVec3,
    r: f64,
    convex: bool,
) -> Option<Section> {
    ball_with(&|p| foot(fa, p), &|p| foot(fb, p), q, t, r, convex)
}

/// [`ball`] between two sides given by their foot functions (a side may
/// be several faces meeting smoothly).
pub(super) fn ball_with(
    fa: &dyn Fn(DVec3) -> (DVec3, DVec3),
    fb: &dyn Fn(DVec3) -> (DVec3, DVec3),
    q: DVec3,
    t: DVec3,
    r: f64,
    convex: bool,
) -> Option<Section> {
    let (_, na) = fa(q);
    let (_, nb) = fb(q);
    let sg = if convex { -1.0 } else { 1.0 };
    let c = q + (na + nb) * (sg * r / (1.0 + na.dot(nb)));
    let (c, pa, pb) = roll(fa, fb, c, q, t, r, sg)?;
    arc_section(q, pa, pb, c, r)
}

/// The centre at (signed) distance `sg * r` from both sides in the plane
/// through `o` square to `t`, searched from `c`, with its feet.
pub(super) fn roll(
    fa: &dyn Fn(DVec3) -> (DVec3, DVec3),
    fb: &dyn Fn(DVec3) -> (DVec3, DVec3),
    mut c: DVec3,
    o: DVec3,
    t: DVec3,
    r: f64,
    sg: f64,
) -> Option<(DVec3, DVec3, DVec3)> {
    for _ in 0..60 {
        let (pa, ma) = fa(c);
        let (pb, mb) = fb(c);
        let res = DVec3::new(
            (c - pa).dot(ma) - sg * r,
            (c - pb).dot(mb) - sg * r,
            (c - o).dot(t),
        );
        if res.length() <= 1e-13 * (1.0 + r) {
            return Some((c, pa, pb));
        }
        let j = DMat3::from_cols(ma, mb, t).transpose();
        if j.determinant().abs() <= 1e-12 {
            return None;
        }
        c -= j.inverse() * res;
        if !c.is_finite() {
            return None;
        }
    }
    None
}

/// The centre of a section's arc of radius `r`.
pub(super) fn centre(sec: &Section, r: f64) -> DVec3 {
    let [pa, mid, pb] = sec.pts;
    mid - (mid - (pa + pb) / 2.0).normalize() * (r / sec.w)
}

/// The section of the circular arc of radius `r` about `c` from `pa` to
/// `pb` (less than a half turn), seen from chain point `q`.
pub(super) fn arc_section(q: DVec3, pa: DVec3, pb: DVec3, c: DVec3, r: f64) -> Option<Section> {
    let (da, db) = (pa - c, pb - c);
    let cos = (da.dot(db) / (r * r)).clamp(-1.0, 1.0);
    let half = cos.acos() / 2.0;
    if !(half > 1e-6 && half < 1.5) {
        return None;
    }
    let m = (da + db).normalize();
    let mid = c + m * (r / half.cos());
    let reach = pa.distance(q).max(pb.distance(q));
    Some(Section {
        q,
        pts: [pa, mid, pb],
        w: half.cos(),
        reach,
    })
}

pub(crate) struct Ctx<'a> {
    pub(super) solid: &'a Solid,
    pub(super) chain: &'a Chain,
    kind: Kind,
    convex: bool,
    /// Per side, the places where it changes face.
    junctions: [Vec<Junction>; 2],
    /// A variable radius (in place of `Kind::Fillet`'s): the law and the
    /// arc length at chain parameters `i / LAW_STEPS`.
    law: Option<(RadiusLaw, Vec<f64>)>,
    /// Per chain edge, the path of the ball's centre where the planes
    /// square to the edge fold over (`super::spine`).
    spines: Vec<Option<super::spine::Spine>>,
}

/// Arc length samples per chain edge for a variable radius.
const LAW_STEPS: usize = 64;

/// A variable radius given along a chain: radii at points (anywhere near
/// the chain; each is projected on it) and the law between them. Points
/// at the ends of an open chain left out take `end`.
#[derive(Clone, Debug)]
pub(crate) struct LawSpec {
    pub points: Vec<(DVec3, f64)>,
    pub kind: LawKind,
    pub end: f64,
}

/// Where a side of the chain changes face: at chain vertex `at`, from face
/// `before` to face `after` across edge `edge`.
struct Junction {
    at: usize,
    edge: EdgeId,
    before: FaceId,
    after: FaceId,
    /// `side_of` is positive on the side of `after` times this.
    sign: f64,
}

impl<'a> Ctx<'a> {
    pub(crate) fn new(solid: &'a Solid, chain: &'a Chain, kind: Kind, convex: bool) -> Ctx<'a> {
        let mut ctx = Ctx {
            solid,
            chain,
            kind,
            convex,
            junctions: [Vec::new(), Vec::new()],
            law: None,
            spines: Vec::new(),
        };
        let k = chain.edges.len();
        for side in 0..2 {
            for i in 0..k {
                if !chain.closed && i == 0 {
                    continue;
                }
                let (before, after) = (chain.sides[side][(i + k - 1) % k], chain.sides[side][i]);
                if before == after {
                    continue;
                }
                let v = chain.vertex(solid, i);
                let Some(edge) = junction(solid, before, after, v) else {
                    continue;
                };
                // A point of the chain just past the vertex lies on the side
                // of `after`.
                let probe = ctx.at(i as f64 + 0.05).0;
                let mut j = Junction {
                    at: i,
                    edge,
                    before,
                    after,
                    sign: 1.0,
                };
                j.sign = ctx.side_of(&j, probe).signum();
                ctx.junctions[side].push(j);
            }
        }
        ctx
    }

    /// Follows the ball's centre along the edges where the sections square
    /// to them would fold over. With a variable radius the sections stay.
    pub(super) fn unfold(&mut self) -> Result<(), GeneralError> {
        if self.law.is_none() {
            self.spines = super::spine::spines(self).map_err(|()| no_ball())?;
        }
        Ok(())
    }

    pub(super) fn kind(&self) -> Kind {
        self.kind
    }

    /// How many edges the chain has.
    pub(super) fn edges(&self) -> usize {
        self.chain.edges.len()
    }

    /// The side of the faces the ball lies on (the sign of its distance).
    pub(super) fn sign(&self) -> f64 {
        if self.convex {
            -1.0
        } else {
            1.0
        }
    }

    /// Point and unit tangent at share `f` of chain edge `i`, its end too.
    pub(super) fn at_edge(&self, i: usize, f: f64) -> (DVec3, DVec3) {
        let e = &self.solid.edges[self.chain.edges[i]];
        if self.chain.forward[i] {
            let t = e.t0 + f * (e.t1 - e.t0);
            (e.eval(t), e.curve.d1(t).normalize())
        } else {
            let t = e.t1 - f * (e.t1 - e.t0);
            (e.eval(t), -e.curve.d1(t).normalize())
        }
    }

    /// The share of chain edge `i` nearest to `p`.
    pub(super) fn share(&self, i: usize, p: DVec3) -> f64 {
        let e = &self.solid.edges[self.chain.edges[i]];
        let mut t = e.curve.project(p);
        if let Some(per) = e.curve.period() {
            t = nearest_periodic(t, 0.5 * (e.t0 + e.t1), per);
        }
        let f = ((t - e.t0) / (e.t1 - e.t0)).clamp(0.0, 1.0);
        if self.chain.forward[i] {
            f
        } else {
            1.0 - f
        }
    }

    /// Sets the variable radius of `spec` (its points projected on the
    /// chain); `None` if the law cannot be made (a radius not positive, two
    /// points at one place, an open chain without its ends).
    pub(super) fn set_law(&mut self, spec: &LawSpec) -> Option<()> {
        let k = self.chain.edges.len();
        let n = k * LAW_STEPS;
        let mut table = vec![0.0];
        let mut pts: Vec<DVec3> = vec![self.at(0.0).0];
        for i in 1..=n {
            let p = self.at(i as f64 / LAW_STEPS as f64).0;
            table.push(table[i - 1] + p.distance(pts[i - 1]));
            pts.push(p);
        }
        let total = table[n];
        // The chain parameter nearest `x`: the nearest sample, refined by
        // golden-section search on the two samples' spans.
        let nearest = |x: DVec3| -> f64 {
            let i = (0..=n)
                .min_by(|&a, &b| pts[a].distance(x).total_cmp(&pts[b].distance(x)))
                .unwrap_or(0);
            let step = 1.0 / LAW_STEPS as f64;
            let (mut lo, mut hi) = ((i as f64 - 1.0) * step, (i as f64 + 1.0) * step);
            if !self.chain.closed {
                lo = lo.max(0.0);
                hi = hi.min(k as f64);
            }
            let g = 0.5 * (5f64.sqrt() - 1.0);
            for _ in 0..80 {
                let (a, b) = (hi - g * (hi - lo), lo + g * (hi - lo));
                if self.at(a).0.distance(x) < self.at(b).0.distance(x) {
                    hi = b;
                } else {
                    lo = a;
                }
            }
            0.5 * (lo + hi)
        };
        let arc = |s: f64| -> f64 {
            let x = s * LAW_STEPS as f64;
            let i = (x.floor().max(0.0) as usize).min(n - 1);
            table[i] + (x - i as f64) * (table[i + 1] - table[i])
        };
        let mut points: Vec<(f64, f64)> = spec
            .points
            .iter()
            .map(|&(p, r)| (arc(nearest(p)), r))
            .collect();
        let period = if self.chain.closed {
            Some(total)
        } else {
            for end in [0.0, total] {
                if !points
                    .iter()
                    .any(|x| (x.0 - end).abs() <= 1e-6 * (1.0 + total))
                {
                    points.push((end, spec.end));
                }
            }
            for x in &mut points {
                if x.0 <= 1e-6 * (1.0 + total) {
                    x.0 = 0.0;
                } else if x.0 >= total - 1e-6 * (1.0 + total) {
                    x.0 = total;
                }
            }
            None
        };
        if points.is_empty() {
            points.push((0.0, spec.end));
        }
        let law = RadiusLaw::new(&points, spec.kind, period)?;
        self.law = Some((law, table));
        Some(())
    }

    /// The fillet radius at chain parameter `s`: the law's, else `r`.
    pub(super) fn radius(&self, s: f64, r: f64) -> f64 {
        let Some((law, table)) = &self.law else {
            return r;
        };
        let k = self.chain.edges.len() as f64;
        let s = if self.chain.closed {
            s.rem_euclid(k)
        } else {
            s.clamp(0.0, k)
        };
        let n = table.len() - 1;
        let x = s * LAW_STEPS as f64;
        let i = (x.floor().max(0.0) as usize).min(n - 1);
        law.radius(table[i] + (x - i as f64) * (table[i + 1] - table[i]))
    }

    /// Point and unit tangent at chain parameter `s ∈ [0, k)` (edge `⌊s⌋`;
    /// an open chain: `s ∈ [0, k]`, and past its ends straight on, one mm
    /// per unit).
    pub(crate) fn at(&self, s: f64) -> (DVec3, DVec3) {
        let k = self.chain.edges.len();
        let s = if self.chain.closed {
            s.rem_euclid(k as f64)
        } else {
            let on = s.clamp(0.0, k as f64);
            if on != s {
                let (q, t) = self.at(on);
                return (q + t * (s - on), t);
            }
            s
        };
        let i = (s.floor() as usize).min(k - 1);
        self.at_edge(i, s - i as f64)
    }

    /// The edge of the chain at parameter `s` and how far along it.
    fn edge_at(&self, s: f64) -> (usize, f64) {
        let k = self.chain.edges.len();
        let s = if self.chain.closed {
            s.rem_euclid(k as f64)
        } else {
            s.clamp(0.0, k as f64)
        };
        let i = (s.floor() as usize).min(k - 1);
        (i, s - i as f64)
    }

    /// Which side of a junction edge `x` lies on (positive: `after`'s, up to
    /// the junction's sign), in the tangent plane of the faces there.
    fn side_of(&self, j: &Junction, x: DVec3) -> f64 {
        let e = &self.solid.edges[j.edge];
        let t = e.curve.project(x);
        let p = e.curve.eval(t);
        let d = e.curve.d1(t);
        let (_, n) = foot(&self.solid.faces[j.after], p);
        (x - p).dot(n.cross(d)) * j.sign
    }

    /// The changes of face of `side` around a contact `x`: the faces before
    /// and after, and how far `x` lies from the edge between them.
    pub(super) fn changes(&self, side: usize, x: DVec3, reach: f64) -> Vec<([FaceId; 2], f64)> {
        let near = |j: &&Junction| self.at(j.at as f64).0.distance(x) < 4.0 * reach;
        let off = |j: &Junction| {
            let c = &self.solid.edges[j.edge].curve;
            let d = c.d1(c.project(x)).length();
            ([j.before, j.after], self.side_of(j, x).abs() / d)
        };
        self.junctions[side].iter().filter(near).map(off).collect()
    }

    /// The face of side `side` along the chain's edge at `s` (the chain
    /// point lies on it).
    pub(crate) fn chain_face(&self, side: usize, s: f64) -> &Face {
        let (i, _) = self.edge_at(s);
        &self.solid.faces[self.chain.sides[side][i]]
    }

    /// Foot point and outward normal of side `side` nearest `p`, for a
    /// point near the chain at parameter `s`: on the face of the chain's
    /// edge there, or on the face across the junction at the nearer end of
    /// that edge when the foot lies beyond it.
    pub(super) fn foot(&self, side: usize, s: f64, p: DVec3) -> (DVec3, DVec3) {
        let (_, q, n) = self.foot_on(side, s, p);
        (q, n)
    }

    /// [`Ctx::foot`] with the face it lies on.
    pub(super) fn foot_on(&self, side: usize, s: f64, p: DVec3) -> (FaceId, DVec3, DVec3) {
        let (i, f) = self.edge_at(s);
        let k = self.chain.edges.len();
        let own = self.chain.sides[side][i];
        let found = foot_beyond(&self.solid.faces[own], p);
        let found = (own, found.0, found.1);
        let end = if f < 0.5 { i } else { (i + 1) % k };
        let Some(j) = self.junctions[side].iter().find(|j| j.at == end) else {
            return found;
        };
        // `own` is `after` at the start of the edge, `before` at its end.
        let beyond = if j.after == own {
            self.side_of(j, found.1) < 0.0
        } else {
            self.side_of(j, found.1) > 0.0
        };
        if !beyond {
            return found;
        }
        let other = if j.after == own { j.before } else { j.after };
        let (q, n) = foot(&self.solid.faces[other], p);
        (other, q, n)
    }

    pub(super) fn section(&self, s: f64) -> Option<Section> {
        let (i, f) = self.edge_at(s);
        let along = self.chain.closed || (0.0..=self.edges() as f64).contains(&s);
        let spine = self.spines.get(i).and_then(Option::as_ref);
        if let (Kind::Fillet(r), Some(spine), true) = (self.kind, spine, along) {
            let (o, d, share) = spine.at(f);
            let (c, pa, pb) = roll(
                &|p| self.foot(0, s, p),
                &|p| self.foot(1, s, p),
                o,
                o,
                d,
                r,
                self.sign(),
            )?;
            let (q, _) = self.at_edge(i, share);
            return arc_section(q, pa, pb, c, r);
        }
        let (q, t) = self.at(s);
        self.section_square(s, q, t)
    }

    /// The section in the plane through chain point `q` square to `t`.
    pub(super) fn section_square(&self, s: f64, q: DVec3, t: DVec3) -> Option<Section> {
        let (_, na) = foot(self.chain_face(0, s), q);
        let (_, nb) = foot(self.chain_face(1, s), q);
        match self.kind {
            Kind::Fillet(r) => ball_with(
                &|p| self.foot(0, s, p),
                &|p| self.foot(1, s, p),
                q,
                t,
                self.radius(s, r),
                self.convex,
            ),
            Kind::Chamfer {
                first,
                length,
                other,
            } => {
                let into = [na.cross(t), nb.cross(-t)];
                let p1 = self.chord(first, s, q, t, into[first], length)?;
                let second = 1 - first;
                let p2 = match other {
                    ChamferEnd::Length(l) => self.chord(second, s, q, t, into[second], l)?,
                    ChamferEnd::Angle(angle) => {
                        let u = (q - p1).normalize();
                        let w = into[second] - t * into[second].dot(t);
                        let w = (w - u * w.dot(u)).normalize();
                        let d = u * angle.cos() + w * angle.sin();
                        self.ray_hit(second, s, p1, d, 4.0 * length)?
                    }
                };
                let (pa, pb) = if first == 0 { (p1, p2) } else { (p2, p1) };
                Some(Section {
                    q,
                    pts: [pa, (pa + pb) / 2.0, pb],
                    w: 1.0,
                    reach: pa.distance(q).max(pb.distance(q)),
                })
            }
        }
    }

    /// The first point where the ray `p + λ·d` (`0 < λ ≤ max`) meets the
    /// surface of face `side`.
    fn ray_hit(&self, side: usize, s: f64, p: DVec3, d: DVec3, max: f64) -> Option<DVec3> {
        let h = |l: f64| {
            let x = p + d * l;
            let (f, n) = self.foot(side, s, x);
            (x - f).dot(n)
        };
        let n = 400;
        let step = max / n as f64;
        let mut lo = step * 1e-3;
        let h0 = h(lo);
        let mut hi = None;
        for i in 1..=n {
            let l = step * i as f64;
            if (h(l) <= 0.0) != (h0 <= 0.0) {
                hi = Some(l);
                break;
            }
            lo = l;
        }
        let mut hi = hi?;
        for _ in 0..200 {
            let m = 0.5 * (lo + hi);
            if m <= lo || m >= hi {
                break;
            }
            if (h(m) <= 0.0) == (h0 <= 0.0) {
                lo = m;
            } else {
                hi = m;
            }
        }
        let (f, _) = self.foot(side, s, p + d * (0.5 * (lo + hi)));
        Some(f)
    }

    /// The point of face `side` in the normal plane at `q` at distance `d`
    /// from `q`, starting along `into`.
    fn chord(&self, side: usize, s: f64, q: DVec3, t: DVec3, into: DVec3, d: f64) -> Option<DVec3> {
        let mut x = q + into.normalize() * d;
        for _ in 0..400 {
            let (p, _) = self.foot(side, s, x);
            let mut w = p - q;
            w -= t * w.dot(t);
            let next = q + w.normalize() * d;
            let moved = next.distance(x);
            x = next;
            if moved <= 1e-15 * (1.0 + d) {
                break;
            }
        }
        let (p, _) = self.foot(side, s, x);
        let ok = (p.distance(q) - d).abs() <= 1e-9 && (p - q).dot(t).abs() <= 1e-9;
        ok.then_some(p)
    }
}

/// `x` wrapped into `[−p/2, p/2)`.
pub(super) fn wrap_pm(x: f64, p: f64) -> f64 {
    x - p * (x / p).round()
}

/// A seam of face `side` ending at chain vertex `i` and where the contact
/// row crosses it.
pub(super) struct Crossing {
    pub side: usize,
    pub seam: EdgeId,
    /// The seam's end on the chain (`true`: its start).
    pub at_start: bool,
    /// The chain vertex the seam ends at.
    pub at: usize,
    pub s: f64,
}

pub(super) fn crossings(ctx: &Ctx) -> Result<Vec<Crossing>, GeneralError> {
    let solid = ctx.solid;
    let k = ctx.chain.edges.len();
    let mut out = Vec::new();
    for i in 0..k {
        let v = ctx.chain.vertex(solid, i);
        for side in 0..2 {
            for j in ctx.junctions[side].iter().filter(|j| j.at == i) {
                out.push(junction_crossing(ctx, side, j)?);
            }
        }
        for (g, seam) in solid.edges.iter().enumerate() {
            if !seam.seam || (seam.start != v && seam.end != v) {
                continue;
            }
            if seam.start == v && seam.end == v {
                return Err(GeneralError::Unsupported("a closed seam ends on the chain"));
            }
            let face = solid.edge_faces(g)[0];
            let side = if ctx.chain.on_side(0, face) { 0 } else { 1 };
            let surface = &solid.faces[face].surface;
            let dom = surface.domain();
            let far = if seam.start == v {
                seam.end
            } else {
                seam.start
            };
            let (uv0, uv1) = (
                surface.project(solid.vertices[v]),
                surface.project(solid.vertices[far]),
            );
            // The seam is an iso-parameter line of its periodic direction.
            let (iso_u, period) = match (dom.u_period, dom.v_period) {
                (Some(p), _) if wrap_pm(uv0.x - uv1.x, p).abs() <= 1e-7 => (true, p),
                (_, Some(p)) if wrap_pm(uv0.y - uv1.y, p).abs() <= 1e-7 => (false, p),
                _ => {
                    return Err(GeneralError::Unsupported(
                        "a seam on the chain is not an iso-parameter line",
                    ))
                }
            };
            let level = if iso_u { uv1.x } else { uv1.y };
            let g_of = |s: f64| -> Option<f64> {
                let sec = ctx.section(s)?;
                let uv = surface.project(sec.pts[side * 2]);
                Some(wrap_pm(if iso_u { uv.x } else { uv.y } - level, period))
            };
            // The sign change nearest the vertex within half an edge.
            let n = 64;
            let mut best: Option<(f64, f64)> = None;
            let mut prev: Option<(f64, f64)> = None;
            for j in -n..=n {
                let s = i as f64 + 0.5 * j as f64 / n as f64;
                let Some(gv) = g_of(s) else {
                    prev = None;
                    continue;
                };
                if let Some((ps, pg)) = prev {
                    let small = pg.abs() < period / 4.0 && gv.abs() < period / 4.0;
                    if small && (pg <= 0.0) != (gv <= 0.0) {
                        let d = (0.5 * (ps + s) - i as f64).abs();
                        if best.is_none_or(|b| (0.5 * (b.0 + b.1) - i as f64).abs() > d) {
                            best = Some((ps, s));
                        }
                    }
                }
                prev = Some((s, gv));
            }
            let Some((mut lo, mut hi)) = best else {
                return Err(GeneralError::DoesNotFit(ctx.chain.faces()));
            };
            let glo = g_of(lo).unwrap_or(0.0);
            for _ in 0..200 {
                let mid = 0.5 * (lo + hi);
                if mid <= lo || mid >= hi {
                    break;
                }
                match g_of(mid) {
                    Some(gm) if (gm <= 0.0) == (glo <= 0.0) => lo = mid,
                    Some(_) => hi = mid,
                    None => break,
                }
            }
            out.push(Crossing {
                side,
                seam: g,
                at_start: seam.start == v,
                at: i,
                s: (0.5 * (lo + hi)).rem_euclid(k as f64),
            });
        }
    }
    Ok(out)
}

/// Where the contact row of `side` crosses the junction edge `j` (the
/// sign change of [`Ctx::side_of`] nearest the junction's vertex, within
/// half an edge).
fn junction_crossing(ctx: &Ctx, side: usize, j: &Junction) -> Result<Crossing, GeneralError> {
    let solid = ctx.solid;
    let k = ctx.chain.edges.len();
    let i = j.at;
    let g_of = |s: f64| -> Option<f64> {
        let sec = ctx.section(s)?;
        Some(ctx.side_of(j, sec.pts[side * 2]))
    };
    let n = 64;
    let mut best: Option<(f64, f64)> = None;
    let mut prev: Option<(f64, f64)> = None;
    for m in -n..=n {
        let s = i as f64 + 0.5 * m as f64 / n as f64;
        let Some(gv) = g_of(s) else {
            prev = None;
            continue;
        };
        if let Some((ps, pg)) = prev {
            if (pg <= 0.0) != (gv <= 0.0) {
                let d = (0.5 * (ps + s) - i as f64).abs();
                if best.is_none_or(|b| (0.5 * (b.0 + b.1) - i as f64).abs() > d) {
                    best = Some((ps, s));
                }
            }
        }
        prev = Some((s, gv));
    }
    let Some((mut lo, mut hi)) = best else {
        return Err(GeneralError::DoesNotFit(ctx.chain.faces()));
    };
    let glo = g_of(lo).unwrap_or(0.0);
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if mid <= lo || mid >= hi {
            break;
        }
        match g_of(mid) {
            Some(gm) if (gm <= 0.0) == (glo <= 0.0) => lo = mid,
            Some(_) => hi = mid,
            None => break,
        }
    }
    let v = ctx.chain.vertex(solid, i);
    Ok(Crossing {
        side,
        seam: j.edge,
        at_start: solid.edges[j.edge].start == v,
        at: i,
        s: (0.5 * (lo + hi)).rem_euclid(k as f64),
    })
}

/// Fillets or chamfers the closed `chain` of `solid`. Returns the new solid
/// (faces keep their indices, the new face is the last) and maps of the old
/// edges to new ones.
pub(crate) fn sweep_chain(
    solid: &Solid,
    chain: &Chain,
    kind: Kind,
) -> Result<(Solid, FaceId, Vec<Option<EdgeId>>), GeneralError> {
    sweep_chain_law(solid, chain, kind, None)
}

/// [`sweep_chain`] with a variable radius (a fillet `kind`).
pub(crate) fn sweep_chain_law(
    solid: &Solid,
    chain: &Chain,
    kind: Kind,
    law: Option<&LawSpec>,
) -> Result<(Solid, FaceId, Vec<Option<EdgeId>>), GeneralError> {
    // Convexity from the first point.
    let probe = Ctx::new(solid, chain, kind, true);
    let convex_at = |s: f64| -> Result<bool, GeneralError> {
        let (q, t) = probe.at(s);
        let (_, na) = foot(probe.chain_face(0, s), q);
        let (_, nb) = foot(probe.chain_face(1, s), q);
        let k = na.cross(t).dot(nb);
        if k.abs() <= 1e-6 {
            return Err(GeneralError::Unsupported(
                "the faces are tangent along the edge",
            ));
        }
        Ok(k < 0.0)
    };
    let convex = convex_at(0.5)?;
    for j in 0..(chain.edges.len() * 8) {
        if convex_at(j as f64 / 8.0 + 1.0 / 16.0)? != convex {
            return Err(GeneralError::Unsupported(
                "the edge changes between convex and concave",
            ));
        }
    }
    let mut ctx = Ctx::new(solid, chain, kind, convex);
    if let Some(spec) = law {
        ctx.set_law(spec).ok_or(GeneralError::Unsupported(
            "the radii do not make a law along the chain (two at one place, or one not positive)",
        ))?;
    }
    ctx.unfold()?;
    let cross = crossings(&ctx)?;
    let s0 = cross.first().map_or(0.0, |c| c.s);
    let must: Vec<f64> = cross.iter().map(|c| c.s).collect();
    let fit = fit(&ctx, s0, &must)?;
    super::turns_back::lines_run_on(&ctx, chain, None)?;
    fits(&ctx, &fit, &cross)?;
    let k = chain.edges.len() as f64;
    let period = fit.surface.period();
    // The sample (and so the surface parameter) of every crossing.
    let u_of = |s: f64| -> f64 {
        let r = (s - s0).rem_euclid(k);
        let r = if r >= k - 1e-9 { 0.0 } else { r };
        let i = fit
            .s
            .iter()
            .position(|&x| (x - r).abs() <= 1e-9)
            .unwrap_or(0);
        fit.u[i]
    };

    let mut out = solid.clone();
    let surface = Arc::new(fit.surface.clone());
    // Splits of both rows: (u, vertex); the seam section first.
    let mut splits: [Vec<(f64, VertexId)>; 2] = [Vec::new(), Vec::new()];
    for (side, sp) in splits.iter_mut().enumerate() {
        let p = fit.secs[0].pts[side * 2];
        sp.push((0.0, out.add_vertex(p)));
    }
    let mut seam_u: BTreeMap<EdgeId, (usize, f64)> = BTreeMap::new();
    for c in &cross {
        let u = u_of(c.s);
        let sp = &mut splits[c.side];
        let v = match sp
            .iter()
            .find(|x| (x.0 - u).abs() <= 1e-12 * (1.0 + period))
        {
            Some(x) => x.1,
            None => {
                let i = fit.u.iter().position(|&x| x == u).unwrap_or(0);
                let v = out.add_vertex(fit.secs[i].pts[c.side * 2]);
                sp.push((u, v));
                v
            }
        };
        seam_u.insert(c.seam, (c.side, u));
        // Shorten the seam to the crossing.
        let p = out.vertices[v];
        let e = &mut out.edges[c.seam];
        let t = e.curve.project(p);
        let t = match e.curve.period() {
            Some(per) => nearest_periodic(t, if c.at_start { e.t0 } else { e.t1 }, per),
            None => t,
        };
        if c.at_start {
            e.start = v;
            e.t0 = t;
        } else {
            e.end = v;
            e.t1 = t;
        }
        if e.t1 - e.t0 <= 1e-9 || e.curve.eval(t).distance(p) > tol::LINEAR / 2.0 {
            return Err(GeneralError::DoesNotFit(chain.faces()));
        }
    }
    // The contact rows as edges: pieces between the splits.
    let mut pieces: [Vec<EdgeId>; 2] = [Vec::new(), Vec::new()];
    let mut split_index: [BTreeMap<u64, usize>; 2] = [BTreeMap::new(), BTreeMap::new()];
    for side in 0..2 {
        splits[side].sort_by(|x, y| x.0.total_cmp(&y.0));
        let curve = Curve::Bspline(Arc::new(fit.surface.row(side * 2)));
        let n = splits[side].len();
        for i in 0..n {
            let (a, va) = splits[side][i];
            let (b, vb) = if i + 1 < n {
                splits[side][i + 1]
            } else {
                (period, splits[side][0].1)
            };
            pieces[side].push(out.add_edge(curve.clone(), [a, b], va, vb, false));
            split_index[side].insert(a.to_bits(), i);
        }
    }
    // The seam section of the new face.
    let (pa, pb) = (fit.secs[0].pts[0], fit.secs[0].pts[2]);
    let seam_curve = match kind {
        Kind::Fillet(r) => super::open::arc_curve(&fit.secs[0], ctx.radius(fit.s0, r)),
        Kind::Chamfer { .. } => {
            let d = pb - pa;
            (
                Curve::Line(Line {
                    origin: pa,
                    dir: d.normalize(),
                }),
                [0.0, d.length()],
            )
        }
    };
    let seam = out.add_edge(
        seam_curve.0,
        seam_curve.1,
        splits[0][0].1,
        splits[1][0].1,
        true,
    );
    // Rewrite the loops of the faces of side 0 (forward) and side 1
    // (reversed).
    let chain_set: Vec<EdgeId> = chain.edges.clone();
    for side in 0..2 {
        let n = pieces[side].len();
        let run = |from: Option<usize>, to: Option<usize>| -> Vec<CoEdge> {
            // From split `from` to split `to` along the chain direction
            // (side 0) or against it (side 1); `None`: a whole turn.
            let (a, b) = (from.unwrap_or(0), to.unwrap_or(0));
            let mut v = Vec::new();
            if side == 0 {
                let mut i = a;
                loop {
                    v.push(CoEdge::fwd(pieces[0][i]));
                    i = (i + 1) % n;
                    if i == b {
                        break;
                    }
                }
            } else {
                let mut i = a;
                loop {
                    i = (i + n - 1) % n;
                    v.push(CoEdge::rev(pieces[1][i]));
                    if i == b {
                        break;
                    }
                }
            }
            v
        };
        let split_of = |e: EdgeId| -> Option<usize> {
            let (s, u) = *seam_u.get(&e)?;
            (s == side).then(|| split_index[side].get(&u.to_bits()).copied())?
        };
        for f in chain.side_faces(side) {
            let face = &mut out.faces[f];
            for lp in face.loops.iter_mut() {
                if !lp.iter().any(|ce| chain_set.contains(&ce.edge)) {
                    continue;
                }
                if lp.iter().all(|ce| chain_set.contains(&ce.edge)) {
                    *lp = run(None, None);
                    continue;
                }
                let first = lp
                    .iter()
                    .position(|ce| !chain_set.contains(&ce.edge))
                    .unwrap_or(0);
                lp.rotate_left(first);
                let mut new = Vec::new();
                let mut i = 0;
                while i < lp.len() {
                    if !chain_set.contains(&lp[i].edge) {
                        new.push(lp[i]);
                        i += 1;
                        continue;
                    }
                    let before = lp[i - 1].edge;
                    let mut j = i;
                    while j < lp.len() && chain_set.contains(&lp[j].edge) {
                        j += 1;
                    }
                    let after = lp[j % lp.len()].edge;
                    let (Some(a), Some(b)) = (split_of(before), split_of(after)) else {
                        return Err(GeneralError::Unsupported(
                            "the chain meets its faces in a way not supported yet",
                        ));
                    };
                    new.extend(run(Some(a), Some(b)));
                    i = j;
                }
                *lp = new;
            }
        }
    }
    // The new face uses the contact rows against `a` and `b`: the contact on
    // `a` back, the seam, the contact on `b`, the seam back (clockwise in
    // (u, v)), so its outward normal is `−∂S/∂u × ∂S/∂v`.
    let mut lp: Vec<CoEdge> = pieces[0].iter().rev().map(|&e| CoEdge::rev(e)).collect();
    lp.push(CoEdge::fwd(seam));
    lp.extend(pieces[1].iter().map(|&e| CoEdge::fwd(e)));
    lp.push(CoEdge::rev(seam));
    let sec = &fit.secs[0];
    let (_, na) = ctx.foot(0, fit.s0, sec.q);
    let (_, nb) = ctx.foot(1, fit.s0, sec.q);
    let n = fit.surface.normal(glam::DVec2::new(0.0, 0.5));
    let reversed = n.dot(na + nb) < 0.0;
    let face = out.add_face(Surface::Sweep(surface), reversed, vec![lp]);
    let shell = out
        .shells
        .iter()
        .position(|s| s.faces.contains(&chain.a))
        .unwrap_or(0);
    out.shells[shell].faces.push(face);
    crate::revolved_sweep::rim_circles(&mut out, face);
    let map = drop_edges(&mut out, &chain_set);
    // A side that changes face across junctions is built only where the
    // result checks; otherwise (a junction loop whose sides both change,
    // such as a spout over a body and its round) the refusal says why.
    let junctions = ctx.junctions.iter().any(|j| !j.is_empty());
    check_solid(&out).map_err(|d| {
        if junctions {
            GeneralError::Unsupported(SMOOTH_JUNCTION)
        } else {
            GeneralError::Invalid(d)
        }
    })?;
    Ok((out, face, map))
}

/// The centre of a fillet section's arc.
pub(super) fn centre_of(sec: &Section, r: f64) -> DVec3 {
    let m = (sec.pts[0] + sec.pts[2]) / 2.0;
    let dir = (m - sec.pts[1]).normalize();
    let half = (sec.pts[0] - m).length();
    m + dir * (r * r - half * half).max(0.0).sqrt()
}

/// Removes `edges` and the vertices no edge uses any more; returns the map
/// of old edge indices to new ones.
pub(super) fn drop_edges(s: &mut Solid, edges: &[EdgeId]) -> Vec<Option<EdgeId>> {
    let mut map = vec![None; s.edges.len()];
    let mut kept = Vec::new();
    for (i, e) in s.edges.iter().enumerate() {
        if !edges.contains(&i) {
            map[i] = Some(kept.len());
            kept.push(e.clone());
        }
    }
    let mut used = vec![false; s.vertices.len()];
    for e in &kept {
        used[e.start] = true;
        used[e.end] = true;
    }
    let mut vmap = vec![usize::MAX; s.vertices.len()];
    let mut verts = Vec::new();
    for (i, &p) in s.vertices.iter().enumerate() {
        if used[i] {
            vmap[i] = verts.len();
            verts.push(p);
        }
    }
    for e in &mut kept {
        e.start = vmap[e.start];
        e.end = vmap[e.end];
    }
    for f in &mut s.faces {
        for lp in &mut f.loops {
            for ce in lp.iter_mut() {
                ce.edge = map[ce.edge].unwrap_or(usize::MAX);
            }
        }
    }
    s.edges = kept;
    s.vertices = verts;
    map
}
