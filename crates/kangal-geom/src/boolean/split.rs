// SPDX-License-Identifier: AGPL-3.0-or-later
//! Split: a solid, a sheet or a wire cut by a cutting sheet, one side kept
//! (docs/design/cutting-tools.md). The kernel of Split (Part Design
//! and Surface Design) and of Trim.
//!
//! A solid or a sheet goes through the boolean pipeline with another
//! selection:
//!
//! 1. **Imprint** the body and the cutter on each other (as for a boolean).
//! 2. **Keep** the body's pieces on the kept side of the cutter: the side
//!    its normal points to ([`Keep::Front`]) or the other ([`Keep::Back`]).
//!    The pieces that the cut does not part (joined by an edge that is not
//!    on the cutter) are one region with one side, judged at interior
//!    points of the region's pieces beside the cut by the normal of the
//!    cutter at the nearest point of it ([`regions`]). A face far from the
//!    cut (a bottle's bottom when the neck trims the shoulder) takes the
//!    side of what it hangs on, not the side of the cutter's surface
//!    carried on past its boundary.
//! 3. For a solid, the cutter's pieces inside the solid **close** it: they
//!    are turned so that their outward normal leaves the kept material.
//! 4. **Assemble** as a boolean does (a solid), or into a sheet whose
//!    boundary is the cut.
//!
//! A cutter that does not reach through a solid leaves the kept pieces
//! open: [`SplitError::NotThrough`], so such a Split is refused. A
//! plane cuts as a square sheet larger than the body ([`plane_cutter`]).
//!
//! A wire is cut edge by edge ([`split_wire`]): the pieces of every edge on
//! the kept side, with their ends placed on the cutter by bisection.
//! A wire cut by curves or points ([`split_curve`]) keeps the piece from
//! its start to the first cut, or from the last cut to its end.

use super::assemble::{self, OutFace};
use super::chart::{FaceChart, Where};
use super::classify::point_in;
use super::imprint::{imprint, Input, PieceFace};
use super::{agree, piece_point, BooleanError, EdgeOrigin, FaceOrigin, FaceRef, History, Operand};
use crate::brep::{BodyKind, CoEdge, Solid};
use crate::check::{check_sheet, check_solid, check_wire, Defect};
use crate::curve::Curve;
use crate::geom::Plane;
use crate::profile::{Loop, Region};
use crate::tess::tessellate;
use crate::tol;
use crate::wireframe::{runs, Side};
use glam::{DVec2, DVec3};
use std::fmt;
use std::sync::Arc;

/// Which side of the cutter is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    /// The side the cutter's normal points to (the positive side, an
    /// orientation of 1 for a surface).
    Front,
    /// The other side.
    Back,
}

impl Keep {
    pub fn other(self) -> Keep {
        match self {
            Keep::Front => Keep::Back,
            Keep::Back => Keep::Front,
        }
    }
}

/// What a split made: the kept body and where its faces come from (operand
/// A is the body, B the cutter: the faces that close a split solid).
#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    pub body: Solid,
    pub history: History,
}

/// Why a split failed.
#[derive(Clone, Debug, PartialEq)]
pub enum SplitError {
    /// The body is not a solid, a sheet or a wire, or the cutter not a
    /// sheet.
    Kind,
    /// An input does not pass its check.
    InvalidInput {
        operand: Operand,
        defects: Vec<Defect>,
    },
    /// The cutter does not meet the body.
    NoIntersection,
    /// Nothing of the body lies on the kept side.
    Empty,
    /// The cutter does not cut the solid through: what is kept is not
    /// closed.
    NotThrough,
    /// A piece lies on the cutter or the side could not be judged.
    Undecided,
    /// The imprint or the assembly failed.
    Boolean(BooleanError),
}

impl From<BooleanError> for SplitError {
    fn from(e: BooleanError) -> Self {
        SplitError::Boolean(e)
    }
}

impl fmt::Display for SplitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SplitError::Kind => write!(f, "the body or the cutter is of the wrong kind"),
            SplitError::InvalidInput { operand, defects } => {
                let why = crate::check::said(defects);
                write!(f, "{operand} cannot be used: {why}")
            }
            SplitError::NoIntersection => write!(f, "the cutter does not meet the body"),
            SplitError::Empty => write!(f, "nothing lies on the kept side"),
            SplitError::NotThrough => write!(f, "the cutter does not cut the solid through"),
            SplitError::Undecided => write!(f, "a piece lies on the cutter"),
            SplitError::Boolean(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for SplitError {}

/// A point closer to the cutter than this is on it.
const ON: f64 = 10.0 * tol::LINEAR;

/// The cutter's faces, ready for side tests.
struct Cutter<'a> {
    solid: &'a Solid,
    charts: Vec<Arc<FaceChart>>,
}

impl<'a> Cutter<'a> {
    fn new(solid: &'a Solid) -> Result<Cutter<'a>, SplitError> {
        let charts = solid
            .faces
            .iter()
            .map(|f| FaceChart::shared(&solid.vertices, &solid.edges, f))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| SplitError::Undecided)?;
        Ok(Cutter { solid, charts })
    }

    /// The distance of `p` from the cutter along its normal at the nearest
    /// point of it: positive in front. The nearest point inside a face is
    /// preferred; past the cutter's boundary its surface is taken as it
    /// goes on.
    fn signed(&self, p: DVec3) -> Option<f64> {
        let mut best: Option<(bool, f64, f64)> = None;
        for (face, chart) in self.solid.faces.iter().zip(&self.charts) {
            let (uv, q) = face.surface.closest(p);
            if !q.is_finite() {
                continue;
            }
            let inside = chart.contains(q) != Where::Out;
            let d = p.distance(q);
            let s = (p - q).dot(face.normal(uv));
            let better = match best {
                None => true,
                Some((bi, bd, _)) => (inside && !bi) || (inside == bi && d < bd),
            };
            if better {
                best = Some((inside, d, s));
            }
        }
        best.map(|b| b.2)
    }

    /// Whether the cutter is one flat face that reaches past all of `body`:
    /// the side of a point then says whether the split keeps it.
    fn spans(&self, body: &Solid) -> bool {
        let [face] = &self.solid.faces[..] else {
            return false;
        };
        let over = |&p: &DVec3| self.charts[0].contains(face.surface.closest(p).1) == Where::In;
        matches!(face.surface, crate::surface::Surface::Plane(_)) && body.vertices.iter().all(over)
    }

    /// The side of `p`, `None` on the cutter.
    fn side(&self, p: DVec3) -> Option<Keep> {
        let s = self.signed(p)?;
        if s.abs() <= ON {
            None
        } else if s > 0.0 {
            Some(Keep::Front)
        } else {
            Some(Keep::Back)
        }
    }
}

/// The side of the cutting sheet `cutter` point `p` lies on, `None` when it
/// lies on the cutter (or the cutter has no faces).
pub fn side_of(cutter: &Solid, p: DVec3) -> Option<Keep> {
    Cutter::new(cutter).ok()?.side(p)
}

/// A square planar sheet in the plane through `origin` with unit normal
/// `normal` (its outward normal), large enough to cut through everything
/// of `around`: the cutter of a split by a plane.
pub fn plane_cutter(origin: DVec3, normal: DVec3, around: &Solid) -> Option<Solid> {
    let n = normal.try_normalize()?;
    let mesh = tessellate(around);
    let pts = mesh
        .tris
        .iter()
        .flat_map(|t| t.p)
        .chain(mesh.edges.iter().flatten().copied())
        .chain(around.vertices.iter().copied());
    let (lo, hi) = pts.fold(None, |acc: Option<(DVec3, DVec3)>, p| match acc {
        None => Some((p, p)),
        Some((lo, hi)) => Some((lo.min(p), hi.max(p))),
    })?;
    let centre = 0.5 * (lo + hi);
    let size = (hi - lo).length() + 10.0;
    // The centre of the square: the body's centre, onto the plane.
    let foot = centre - n * (centre - origin).dot(n);
    let x = n.any_orthonormal_vector();
    let y = n.cross(x);
    let plane = Plane { origin: foot, x, y };
    let s = size;
    let square = vec![
        DVec2::new(-s, -s),
        DVec2::new(s, -s),
        DVec2::new(s, s),
        DVec2::new(-s, s),
    ];
    let region = Region {
        outer: Loop::polygon(square, vec![0, 1, 2, 3]),
        holes: Vec::new(),
    };
    crate::body::planar_sheet(&plane, &[region]).ok()
}

/// The face of the result made from piece `p`, turned over when `flip`.
pub(super) fn out_face(p: &PieceFace, flip: bool) -> OutFace {
    OutFace {
        surface: p.surface.clone(),
        reversed: p.reversed != flip,
        loops: if flip {
            p.loops
                .iter()
                .map(|lp| {
                    lp.iter()
                        .rev()
                        .map(|ce| CoEdge {
                            edge: ce.edge,
                            reversed: !ce.reversed,
                        })
                        .collect()
                })
                .collect()
        } else {
            p.loops.clone()
        },
        origin: FaceOrigin {
            source: FaceRef {
                operand: p.op,
                face: p.face,
            },
            merged: Vec::new(),
            split: p.split,
            flipped: flip,
        },
    }
}

/// `body` (a solid or a sheet) cut by the sheet `cutter`, the side `keep`
/// kept. A solid stays a solid, closed by the cutter's pieces inside it; a
/// sheet stays a sheet.
pub fn split(body: &Solid, cutter: &Solid, keep: Keep) -> Result<Split, SplitError> {
    let solid = match body.kind() {
        Some(BodyKind::Solid) => true,
        Some(BodyKind::Sheet) => false,
        _ => return Err(SplitError::Kind),
    };
    if cutter.kind() != Some(BodyKind::Sheet) {
        return Err(SplitError::Kind);
    }
    let checked = if solid {
        check_solid(body)
    } else {
        check_sheet(body)
    };
    checked.map_err(|defects| SplitError::InvalidInput {
        operand: Operand::A,
        defects,
    })?;
    check_sheet(cutter).map_err(|defects| SplitError::InvalidInput {
        operand: Operand::B,
        defects,
    })?;
    let inputs = [
        Input::new(Operand::A, body)?,
        Input::new(Operand::B, cutter)?,
    ];
    let imp = imprint(&inputs)?;
    if !imp
        .ws
        .origins
        .iter()
        .any(|o| matches!(o, EdgeOrigin::Intersection { .. }))
    {
        return Err(SplitError::NoIntersection);
    }
    let sides = Cutter::new(cutter)?;
    let a_charts: Vec<&FaceChart> = inputs[0].charts.iter().map(|c| &**c).collect();
    let region_side = regions(&imp, &sides)?;
    let mut out = Vec::new();
    for (i, piece) in imp.pieces.iter().enumerate() {
        let Some((p, _, more)) = piece_point(&imp, piece) else {
            return Err(SplitError::Undecided);
        };
        let points = || std::iter::once(p).chain(more.iter().copied());
        match piece.op {
            Operand::A => {
                if region_side[i] == Some(keep) {
                    out.push(out_face(piece, false));
                }
            }
            Operand::B if solid => {
                let inside = points()
                    .find_map(|q| point_in(&a_charts, &inputs[0].boxes, &inputs[0].bbox, q))
                    .ok_or(SplitError::Undecided)?;
                if inside {
                    // The material is in front of the cutter when the front
                    // is kept: the closing face then faces backwards.
                    out.push(out_face(piece, keep == Keep::Front));
                }
            }
            Operand::B => {}
        }
    }
    if !out.iter().any(|f| f.origin.source.operand == Operand::A) {
        return Err(SplitError::Empty);
    }
    if solid {
        let (s, history) =
            assemble::assemble(&imp.ws, out, super::Merge::Yes).map_err(|e| match e {
                BooleanError::Assembly { .. } => SplitError::NotThrough,
                e => SplitError::Boolean(e),
            })?;
        check_solid(&s).map_err(|_| SplitError::NotThrough)?;
        if agree::is_open(body) || agree::is_open(cutter) {
            let whole = agree::Judge::new(body)?;
            let spans = sides.spans(body);
            agree::checked(Some(&s), &[whole.bounds()], |p| match whole.inside(p)? {
                true if spans => Some(sides.side(p)? == keep),
                true => None,
                false => Some(false),
            })?;
        }
        return Ok(Split { body: s, history });
    }
    let (s, history) = assemble::assemble_sheet(&imp.ws, out)?;
    check_sheet(&s).map_err(|d| SplitError::Boolean(BooleanError::InvalidResult(d)))?;
    Ok(Split { body: s, history })
}

/// Is the workspace edge of `origin` a cut: made where the body meets the
/// cutter?
fn is_intersection(origin: &EdgeOrigin) -> bool {
    match origin {
        EdgeOrigin::Intersection { .. } => true,
        EdgeOrigin::Merged(parts) => parts.iter().any(is_intersection),
        _ => false,
    }
}

/// The side of the cutter each piece of the body is on (`None` for the
/// cutter's own pieces): one side per region, the pieces of the body that
/// the cut does not part. Two pieces are in one region when they share an
/// edge that is not on the cutter (not made by the intersection and not
/// an edge of a cutter piece). A region is judged at the pieces beside the
/// cut, the side most of them are on; a region the cut does not touch (a
/// part of the body the cutter misses) at all its pieces.
fn regions(imp: &super::imprint::Imprint, sides: &Cutter) -> Result<Vec<Option<Keep>>, SplitError> {
    let n = imp.pieces.len();
    let on_cutter: std::collections::HashSet<usize> = imp
        .pieces
        .iter()
        .filter(|p| p.op == Operand::B)
        .flat_map(|p| p.loops.iter().flatten().map(|ce| ce.edge))
        .collect();
    let cut =
        |e: usize| on_cutter.contains(&e) || imp.ws.origins.get(e).is_some_and(is_intersection);
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut by_edge: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let mut beside_cut = vec![false; n];
    for (i, p) in imp.pieces.iter().enumerate() {
        if p.op != Operand::A {
            continue;
        }
        for ce in p.loops.iter().flatten() {
            if cut(ce.edge) {
                beside_cut[i] = true;
                continue;
            }
            match by_edge.get(&ce.edge) {
                Some(&j) => {
                    let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                    parent[a] = b;
                }
                None => {
                    by_edge.insert(ce.edge, i);
                }
            }
        }
    }
    // Votes per region: (front, back) of the pieces beside the cut, then of
    // all its pieces.
    let mut near = vec![(0usize, 0usize); n];
    let mut all = vec![(0usize, 0usize); n];
    for (i, piece) in imp.pieces.iter().enumerate() {
        if piece.op != Operand::A {
            continue;
        }
        let Some((p, _, more)) = piece_point(imp, piece) else {
            return Err(SplitError::Undecided);
        };
        let Some(side) = std::iter::once(p)
            .chain(more.iter().copied())
            .find_map(|q| sides.side(q))
        else {
            continue;
        };
        let r = find(&mut parent, i);
        let vote = |v: &mut (usize, usize)| match side {
            Keep::Front => v.0 += 1,
            Keep::Back => v.1 += 1,
        };
        vote(&mut all[r]);
        if beside_cut[i] {
            vote(&mut near[r]);
        }
    }
    let decide = |(front, back): (usize, usize)| match front.cmp(&back) {
        std::cmp::Ordering::Greater => Some(Keep::Front),
        std::cmp::Ordering::Less => Some(Keep::Back),
        std::cmp::Ordering::Equal => None,
    };
    let mut out = vec![None; n];
    for i in 0..n {
        if imp.pieces[i].op != Operand::A {
            continue;
        }
        let r = find(&mut parent, i);
        let side = if near[r] != (0, 0) {
            decide(near[r])
        } else {
            decide(all[r])
        };
        out[i] = Some(side.ok_or(SplitError::Undecided)?);
    }
    Ok(out)
}

/// For each edge of a split wire, the edge of the input it is a piece of.
pub type WirePieces = Vec<(Curve, [f64; 2], usize)>;

/// The pieces of the edges of `wire` on the kept side of the sheet
/// `cutter`, with the input edge of each, in the order of the input edges
/// and along each edge.
pub fn split_wire(wire: &Solid, cutter: &Solid, keep: Keep) -> Result<WirePieces, SplitError> {
    if wire.kind() != Some(BodyKind::Wire) || cutter.kind() != Some(BodyKind::Sheet) {
        return Err(SplitError::Kind);
    }
    check_wire(wire).map_err(|defects| SplitError::InvalidInput {
        operand: Operand::A,
        defects,
    })?;
    let sides = Cutter::new(cutter)?;
    let side = |p: DVec3| match sides.signed(p) {
        // The band `wireframe::runs` ends a piece in the middle of: as wide
        // as the other wireframe cuts take it, or the end lands on its edge.
        Some(s) if s.abs() <= tol::LINEAR => Side::On,
        Some(s) if (s > 0.0) == (keep == Keep::Front) => Side::In,
        _ => Side::Out,
    };
    let mut out = Vec::new();
    let mut cut = false;
    for (e, edge) in wire.edges.iter().enumerate() {
        let kept = runs(&edge.curve, edge.t0, edge.t1, &side);
        let whole = kept.len() == 1
            && (kept[0][0] - edge.t0).abs() <= tol::PARAM
            && (kept[0][1] - edge.t1).abs() <= tol::PARAM;
        if !whole {
            cut = true;
        }
        for [t0, t1] in kept {
            out.push((edge.curve.clone(), [t0, t1], e));
        }
    }
    if out.is_empty() {
        return Err(SplitError::Empty);
    }
    if !cut {
        return Err(SplitError::NoIntersection);
    }
    Ok(out)
}

/// The wire `wire` cut where the curves `curves` (pieces over parameter
/// ranges) or the points `points` meet it (Split of a curve by curves
/// or points): the piece from the wire's start to the
/// first cut, or with `other` the piece from the last cut to the end. Cuts
/// between the first and the last drop what lies between them, the rule
/// of a Split by several points. A cut at a vertex between two edges parts
/// the wire there; one at the wire's start or end is no cut.
pub fn split_curve(
    wire: &Solid,
    curves: &[(Curve, [f64; 2])],
    points: &[DVec3],
    other: bool,
) -> Result<WirePieces, SplitError> {
    let at = cuts_of(wire, curves, points)?;
    let (Some(&first), Some(&end)) = (at.first(), at.last()) else {
        return Err(SplitError::NoIntersection);
    };
    let mut out = Vec::new();
    for (e, edge) in wire.edges.iter().enumerate() {
        let range = if !other {
            match e.cmp(&first.0) {
                std::cmp::Ordering::Less => Some([edge.t0, edge.t1]),
                std::cmp::Ordering::Equal => Some([edge.t0, first.1]),
                std::cmp::Ordering::Greater => None,
            }
        } else {
            match e.cmp(&end.0) {
                std::cmp::Ordering::Less => None,
                std::cmp::Ordering::Equal => Some([end.1, edge.t1]),
                std::cmp::Ordering::Greater => Some([edge.t0, edge.t1]),
            }
        };
        if let Some([t0, t1]) = range {
            if t1 - t0 > tol::PARAM {
                out.push((edge.curve.clone(), [t0, t1], e));
            }
        }
    }
    if out.is_empty() {
        return Err(SplitError::Empty);
    }
    Ok(out)
}

/// Where the curves and points cut a wire: the edge and the parameter of
/// every cut, in order along it. A cut at a vertex sits at the end of the
/// edge before; the wire's own ends are no cuts.
fn cuts_of(
    wire: &Solid,
    curves: &[(Curve, [f64; 2])],
    points: &[DVec3],
) -> Result<Vec<(usize, f64)>, SplitError> {
    if wire.kind() != Some(BodyKind::Wire) {
        return Err(SplitError::Kind);
    }
    check_wire(wire).map_err(|defects| SplitError::InvalidInput {
        operand: Operand::A,
        defects,
    })?;
    let mut cuts: Vec<(usize, f64)> = Vec::new();
    for (e, edge) in wire.edges.iter().enumerate() {
        for (curve, range) in curves {
            let hits =
                crate::intersect::curve_curve_in(&edge.curve, [edge.t0, edge.t1], curve, *range)
                    .map_err(|_| SplitError::Undecided)?;
            cuts.extend(hits.hits.iter().map(|h| (e, h.ta)));
        }
        for &p in points {
            let mut t = edge.curve.project(p);
            if let Some(period) = edge.curve.period() {
                t = crate::curve::nearest_periodic(t, 0.5 * (edge.t0 + edge.t1), period);
            }
            let t = t.clamp(edge.t0, edge.t1);
            if edge.eval(t).distance(p) <= tol::LINEAR {
                cuts.push((e, t));
            }
        }
    }
    // Cuts at an edge's ends sit at the end of the edge before; the
    // wire's own ends are no cuts.
    let last = wire.edges.len() - 1;
    let mut at: Vec<(usize, f64)> = Vec::new();
    for (e, t) in cuts {
        let edge = &wire.edges[e];
        let p = edge.eval(t);
        let cut = if p.distance(edge.eval(edge.t0)) <= tol::LINEAR {
            (e > 0).then(|| (e - 1, wire.edges[e - 1].t1))
        } else if p.distance(edge.eval(edge.t1)) <= tol::LINEAR {
            (e < last).then_some((e, edge.t1))
        } else {
            Some((e, t))
        };
        at.extend(cut);
    }
    at.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    Ok(at)
}

/// Every piece of `wire` between the cuts [`split_curve`] finds, in order;
/// on a closed one the piece over its start is one, the last of them.
pub fn curve_segments(
    wire: &Solid,
    curves: &[(Curve, [f64; 2])],
    points: &[DVec3],
) -> Result<Vec<WirePieces>, SplitError> {
    let mut at = cuts_of(wire, curves, points)?;
    at.dedup_by(|b, a| a.0 == b.0 && b.1 - a.1 <= tol::PARAM);
    if at.is_empty() {
        return Err(SplitError::NoIntersection);
    }
    let mut out: Vec<WirePieces> = vec![Vec::new()];
    for (e, edge) in wire.edges.iter().enumerate() {
        let mut from = edge.t0;
        for &(_, t) in at.iter().filter(|c| c.0 == e) {
            if t - from > tol::PARAM {
                out.last_mut().expect("one piece at least").push((
                    edge.curve.clone(),
                    [from, t],
                    e,
                ));
            }
            out.push(Vec::new());
            from = t;
        }
        if edge.t1 - from > tol::PARAM {
            out.last_mut().expect("one piece at least").push((
                edge.curve.clone(),
                [from, edge.t1],
                e,
            ));
        }
    }
    out.retain(|piece| !piece.is_empty());
    let (first, last) = (&wire.edges[0], &wire.edges[wire.edges.len() - 1]);
    let closed = first.eval(first.t0).distance(last.eval(last.t1)) <= tol::LINEAR;
    if closed && out.len() > 1 {
        let over = out.remove(0);
        let end = out.len() - 1;
        // One edge all round: over its seam it stays one.
        if wire.edges.len() == 1 && first.curve.period().is_some() {
            out[end][0].1[1] += over[0].1[1] - over[0].1[0];
        } else {
            out[end].extend(over);
        }
    }
    Ok(out)
}
