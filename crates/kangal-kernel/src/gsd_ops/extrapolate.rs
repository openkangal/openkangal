// SPDX-License-Identifier: AGPL-3.0-or-later
//! Extrapolate (docs/design/gsd-offset-extrapolate-blend.md
//! §2): a sheet grown past free edges, a curve past one of its ends.
//!
//! **Surface.** From every point `p` of a boundary edge the extension runs
//! in the face's tangent plane, out of the face: square to the edge
//! (Extremities Normal), or, towards the edge's ends, turning to follow
//! the boundary edges that meet it there (Extremities Tangent; an end
//! where another extrapolated edge continues stays square). Tangent
//! continuity runs straight on; curvature continuity bends on the circle
//! of the surface's normal curvature in that direction, so the extension
//! has the face's tangent plane and normal curvature across the edge. The
//! length is the same everywhere, or reaches a plane; up to a surface the
//! extension is made long enough and cut there. The extension is a
//! B-spline patch fitted through these curves within a tenth of the
//! linear tolerance and, assembled, sewn to the sheet along the edge.
//!
//! **Curve.** The end runs on along its tangent (a line) or on its
//! osculating circle (an arc) for the length, or up to a plane or surface.

use super::blend::Continuity;
use super::own_way::Own;
use super::reach::{reach, way, Way};
use super::{normal_curvature, FIT};
use crate::boolean::split::SplitError;
use crate::brep::{EdgeId, FaceId, Solid};
use crate::bspline::{BsplineError, BsplineSurface, FitTarget, KnotSpace};
use crate::check::{check_sheet, check_wire, Defect};
use crate::curve::Curve;
use crate::geom::Plane;
use crate::sew::{join, JoinError, JoinOptions};
use crate::tol;
use glam::{DVec2, DVec3};
use std::fmt;

/// How far past a limiting surface the extension is made before it is cut
/// there, as a part of the longest way to it.
const PAST: f64 = 1.1;

/// How far an extrapolation goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit<'a> {
    /// This length (mm) from the boundary.
    Length(f64),
    /// Up to this plane.
    UpTo(Plane),
    /// Up to this sheet: to where the way first meets it.
    UpToSheet(&'a Solid),
}

/// The direction of a surface extrapolation at the ends of its boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Extremities {
    /// Following the boundary edges that meet the extrapolated ones.
    #[default]
    Tangent,
    /// Square to the extrapolated edges everywhere.
    Normal,
}

/// How a curvature continuous extrapolation bends on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bending {
    /// As at the border all along: on a circle.
    #[default]
    Even,
    /// Ever less, straight at the end.
    Fading,
    /// By its own equation: a free-form one a short way only
    /// ([`ExtrapolateError::TooFar`]).
    Own,
}

/// What an extrapolation does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtrapolateSpec<'a> {
    pub limit: Limit<'a>,
    /// Tangent or curvature (point continuity is refused).
    pub continuity: Continuity,
    /// With curvature continuity.
    pub bending: Bending,
    pub extremities: Extremities,
    /// The result holds the input and the extension (else the extension).
    pub assemble: bool,
}

impl Limit<'_> {
    /// Why there is no extension where the limit gives no length.
    fn missed(&self) -> ExtrapolateError {
        match self {
            Limit::Length(_) => ExtrapolateError::Degenerate,
            Limit::UpTo(_) | Limit::UpToSheet(_) => ExtrapolateError::Unreached,
        }
    }
}

impl ExtrapolateSpec<'_> {
    pub fn validate(&self) -> Result<(), ExtrapolateError> {
        if let Limit::Length(l) = self.limit {
            if !(l.is_finite() && l > tol::LINEAR) {
                return Err(ExtrapolateError::BadValue("the length must be positive"));
            }
        }
        if self.continuity == Continuity::Point {
            return Err(ExtrapolateError::BadValue(
                "an extrapolation is tangent or curvature continuous",
            ));
        }
        Ok(())
    }
}

/// Where a face or edge of an extrapolation result comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtOrigin {
    /// A face (of a sheet) or an edge (of a wire) of the input.
    Input(usize),
    /// The extension of boundary edge `k` of the request (of the curve
    /// end: 0).
    Extension(usize),
}

/// An extrapolated sheet or curve. Passes [`check_sheet`] (or
/// [`check_wire`]).
#[derive(Clone, Debug)]
pub struct Extrapolated {
    pub body: Solid,
    /// For every face of a sheet (every edge of a wire), where it comes from.
    pub origins: Vec<ExtOrigin>,
}

/// Why there is no extrapolation.
#[derive(Clone, Debug, PartialEq)]
pub enum ExtrapolateError {
    BadValue(&'static str),
    InvalidInput(Vec<Defect>),
    /// No boundary edge was given.
    NoEdges,
    /// The edge is not a free edge of the sheet.
    NotBoundary(EdgeId),
    /// The plane or surface is not reached going out of the boundary.
    Unreached,
    /// The surface or curve cannot go on by itself that far.
    TooFar,
    /// The surface to go up to does not cut the extension through.
    NotThrough(SplitError),
    /// The curve has no free end there (closed, or not a chain).
    NoEnd,
    /// The extension degenerates or could not be fitted.
    Degenerate,
    /// The extension does not sew to the input.
    Join(JoinError),
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for ExtrapolateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExtrapolateError::BadValue(w) => write!(f, "bad value: {w}"),
            ExtrapolateError::InvalidInput(d) => {
                write!(f, "invalid input: {}", crate::check::said(d))
            }
            ExtrapolateError::NoEdges => write!(f, "no boundary edge"),
            ExtrapolateError::NotBoundary(e) => write!(f, "edge {e} is not a free edge"),
            ExtrapolateError::Unreached => write!(f, "the limit is not reached"),
            ExtrapolateError::TooFar => {
                write!(f, "a free-form shape goes on by itself a short way only")
            }
            ExtrapolateError::NotThrough(e) => write!(f, "the limit does not cut: {e}"),
            ExtrapolateError::NoEnd => write!(f, "the curve has no free end there"),
            ExtrapolateError::Degenerate => write!(f, "the extension degenerates"),
            ExtrapolateError::Join(e) => write!(f, "the extension does not sew: {e}"),
            ExtrapolateError::InvalidResult(d) => {
                write!(f, "invalid result: {}", crate::check::said(d))
            }
        }
    }
}

impl std::error::Error for ExtrapolateError {}

/// One boundary edge: its face, the edge, and how the face's loop runs
/// along it (`true`: against the edge).
struct Side {
    face: FaceId,
    edge: EdgeId,
    against: bool,
}

/// The coedge of free edge `e`.
fn side_of(sheet: &Solid, e: EdgeId) -> Option<Side> {
    for (f, face) in sheet.faces.iter().enumerate() {
        for l in &face.loops {
            for ce in l {
                if ce.edge == e {
                    return Some(Side {
                        face: f,
                        edge: e,
                        against: ce.reversed,
                    });
                }
            }
        }
    }
    None
}

/// The neighbours of the coedge of `e` in its loop: the coedge before and
/// after (edge and whether it runs against its edge).
fn neighbours(sheet: &Solid, side: &Side) -> Option<[(EdgeId, bool); 2]> {
    let face = &sheet.faces[side.face];
    for l in &face.loops {
        if let Some(i) = l.iter().position(|ce| ce.edge == side.edge) {
            let n = l.len();
            let prev = l[(i + n - 1) % n];
            let next = l[(i + 1) % n];
            return Some([(prev.edge, prev.reversed), (next.edge, next.reversed)]);
        }
    }
    None
}

/// The unit tangent of edge `e` at its parameter `t`, in the direction a
/// coedge runs (`against`: reversed).
fn tangent(sheet: &Solid, e: EdgeId, t: f64, against: bool) -> DVec3 {
    let d = sheet.edges[e].curve.d1(t).normalize_or_zero();
    if against {
        -d
    } else {
        d
    }
}

/// `sheet` grown past its free edges `edges` (see the module
/// documentation). Passes [`check_sheet`].
pub fn extrapolate_sheet(
    sheet: &Solid,
    edges: &[EdgeId],
    spec: &ExtrapolateSpec,
) -> Result<Extrapolated, ExtrapolateError> {
    crate::diag::refused(
        module_path!(),
        "extrapolate_sheet",
        sheet_in(sheet, edges, spec),
    )
}

fn sheet_in(
    sheet: &Solid,
    edges: &[EdgeId],
    spec: &ExtrapolateSpec,
) -> Result<Extrapolated, ExtrapolateError> {
    spec.validate()?;
    if edges.is_empty() {
        return Err(ExtrapolateError::NoEdges);
    }
    check_sheet(sheet).map_err(ExtrapolateError::InvalidInput)?;
    let uses = sheet.edge_use_counts();
    let mut extensions = Vec::with_capacity(edges.len());
    for &e in edges {
        if e >= sheet.edges.len() || uses[e] != 1 {
            return Err(ExtrapolateError::NotBoundary(e));
        }
        let side = side_of(sheet, e).ok_or(ExtrapolateError::NotBoundary(e))?;
        extensions.push(extension(sheet, &side, edges, spec)?);
    }
    let mut parts: Vec<&Solid> = Vec::new();
    let mut origins_of: Vec<ExtOrigin> = Vec::new();
    if spec.assemble {
        parts.push(sheet);
    }
    parts.extend(extensions.iter());
    let joined = join(
        &parts,
        &JoinOptions {
            connexity: false,
            tangency: false,
            ..JoinOptions::default()
        },
    )
    .map_err(ExtrapolateError::Join)?;
    for &(k, f) in &joined.faces {
        origins_of.push(match (spec.assemble, k) {
            (true, 0) => ExtOrigin::Input(f),
            (true, k) => ExtOrigin::Extension(k - 1),
            (false, k) => ExtOrigin::Extension(k),
        });
    }
    check_sheet(&joined.body).map_err(ExtrapolateError::InvalidResult)?;
    Ok(Extrapolated {
        body: joined.body,
        origins: origins_of,
    })
}

/// The extension of one free edge, a sheet of one face (two around a
/// closed edge) oriented like the face it continues.
fn extension(
    sheet: &Solid,
    side: &Side,
    picked: &[EdgeId],
    spec: &ExtrapolateSpec,
) -> Result<Solid, ExtrapolateError> {
    let edge = &sheet.edges[side.edge];
    let face = &sheet.faces[side.face];
    let (t0, t1) = (edge.t0, edge.t1);
    let closed = edge.is_closed();
    // The unit normal and the square direction out of the face at `t`.
    let frame = |t: f64| -> (DVec3, DVec3, DVec3) {
        let p = edge.eval(t);
        let uv = face.surface.project(p);
        let n = face.normal(uv);
        let along = tangent(sheet, side.edge, t, side.against);
        // Material on the left of the coedge: out is along × n.
        let out = along.cross(n).normalize_or_zero();
        (p, n, out)
    };
    // The directions at the ends for Tangent extremities: the boundary
    // edges meeting there, run on past the vertex.
    let mut end_dirs: [Option<DVec3>; 2] = [None, None];
    if spec.extremities == Extremities::Tangent && !closed {
        if let Some([(prev, prev_rev), (next, next_rev)]) = neighbours(sheet, side) {
            // The coedge before ends at our start (in coedge order); after
            // the vertex it would run on in its own direction.
            let (start_t, end_t) = if side.against { (t1, t0) } else { (t0, t1) };
            let pe = &sheet.edges[prev];
            let ne = &sheet.edges[next];
            let prev_end = if prev_rev { pe.t0 } else { pe.t1 };
            let next_start = if next_rev { ne.t1 } else { ne.t0 };
            let before = tangent(sheet, prev, prev_end, prev_rev);
            let after = -tangent(sheet, next, next_start, next_rev);
            let coedge_ends = [(start_t, before, prev), (end_t, after, next)];
            for (k, (t, dir, other)) in coedge_ends.into_iter().enumerate() {
                if picked.contains(&other) {
                    continue;
                }
                let (_, n, out) = frame(t);
                let d = (dir - n * dir.dot(n)).normalize_or_zero();
                // Only a side edge leaving outwards and clearly across the
                // extrapolated one steers the end.
                if d.dot(out) > 0.2 {
                    // k = 0 is the coedge start: map to the edge's own ends.
                    let at_edge_start = (k == 0) != side.against;
                    end_dirs[if at_edge_start { 0 } else { 1 }] = Some(d);
                }
            }
        }
    }
    // The direction at `t`: square, blended towards the end directions.
    let direction = |t: f64| -> (DVec3, DVec3, DVec3) {
        let (p, n, out) = frame(t);
        let lam = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
        let (_, _, out0) = frame(t0);
        let (_, _, out1) = frame(t1);
        let mut w = out;
        if let Some(d) = end_dirs[0] {
            w += (d - out0) * (1.0 - lam);
        }
        if let Some(d) = end_dirs[1] {
            w += (d - out1) * lam;
        }
        let w = (w - n * w.dot(n)).normalize_or_zero();
        (p, n, w)
    };
    let curvature = spec.continuity == Continuity::Curvature;
    let start = |t: f64| -> Option<(DVec3, DVec3, DVec3, f64)> {
        let (p, n, w) = direction(t);
        if w.length() < 0.5 {
            return None;
        }
        let k = if curvature {
            let uv = face.surface.project(p);
            normal_curvature(&face.surface, uv, n, w).unwrap_or(0.0)
        } else {
            0.0
        };
        Some((p, n, w, k))
    };
    let bending = if curvature {
        spec.bending
    } else {
        Bending::Even
    };
    let begin = |t: f64| -> Option<Way> {
        let (p, n, w, k) = start(t)?;
        let even = way(p, w, n, k);
        Some(match bending {
            Bending::Even => even,
            Bending::Fading => {
                let over = reach(&spec.limit, &even)?;
                even.fading(over)
            }
            Bending::Own => {
                let uv = face.surface.project(p);
                even.by_itself(Own::surface(&face.surface, uv, w)?)
            }
        })
    };
    let course = |t: f64| -> Option<(Way, f64)> {
        let way = begin(t)?;
        let l = reach(&spec.limit, &way)?;
        Some((way, l))
    };
    // Check every point reaches the limit before fitting.
    let mut furthest = 0.0f64;
    for i in 0..=16 {
        let t = t0 + (t1 - t0) * i as f64 / 16.0;
        let (way, l) = course(t).ok_or(spec.limit.missed())?;
        if !way.holds(l) {
            return Err(ExtrapolateError::TooFar);
        }
        furthest = furthest.max(l);
    }
    // Up to a surface: long enough to run through it, cut there below.
    let past = matches!(spec.limit, Limit::UpToSheet(_)).then_some(PAST * furthest);
    let point = |uv: DVec2| -> DVec3 {
        let known = match past {
            Some(l) => begin(uv.x).map(|way| (way, l)),
            None => course(uv.x),
        };
        known.map_or(DVec3::splat(f64::NAN), |(way, l)| way.at(uv.y * l))
    };
    let target = FitTarget {
        point: &point,
        weight: None,
    };
    let spans = if closed { 8 } else { 4 };
    let su =
        KnotSpace::uniform(3, t0, t1, spans, false).map_err(|_| ExtrapolateError::Degenerate)?;
    let sv = KnotSpace::uniform(3, 0.0, 1.0, 1, false).map_err(|_| ExtrapolateError::Degenerate)?;
    let fit = match BsplineSurface::approximate(&target, su, sv, FIT) {
        Ok(f) => f.surface,
        Err(BsplineError::NotWithinTolerance { .. }) | Err(_) => {
            return Err(ExtrapolateError::Degenerate)
        }
    };
    let mut ext = crate::gsd_surface::grid_sheet(&[vec![fit]], closed, false)
        .map_err(|_| ExtrapolateError::Degenerate)?;
    // Orient like the face: its normal at the edge.
    let mid = 0.5 * (t0 + t1);
    let (p, n, _) = frame(mid);
    let ef = &ext.faces[0];
    let en = ef.normal(ef.surface.project(p));
    if en.dot(n) < 0.0 {
        ext.invert_faces();
    }
    if let Limit::UpToSheet(limit) = spec.limit {
        let start = [t0, mid, t1].map(|t| edge.eval(t));
        let far = [t0, mid, t1].map(|t| point(DVec2::new(t, 1.0)));
        ext = super::cut_off(&ext, limit, &start, &far)
            .map_err(ExtrapolateError::NotThrough)?
            .0;
    }
    check_sheet(&ext).map_err(ExtrapolateError::InvalidResult)?;
    Ok(ext)
}

/// The wire `wire` (an open chain of edges) run on past its end nearest
/// `near` (see the module documentation). The result's edges are the
/// input's in order, then the extension (assembled), or the extension.
/// Passes [`check_wire`].
pub fn extrapolate_curve(
    wire: &Solid,
    near: DVec3,
    spec: &ExtrapolateSpec,
) -> Result<Extrapolated, ExtrapolateError> {
    crate::diag::refused(
        module_path!(),
        "extrapolate_curve",
        curve_in(wire, near, spec),
    )
}

fn curve_in(
    wire: &Solid,
    near: DVec3,
    spec: &ExtrapolateSpec,
) -> Result<Extrapolated, ExtrapolateError> {
    spec.validate()?;
    check_wire(wire).map_err(ExtrapolateError::InvalidInput)?;
    // The free ends: vertices used once.
    let mut count = vec![0usize; wire.vertices.len()];
    for e in &wire.edges {
        count[e.start] += 1;
        count[e.end] += 1;
    }
    let end = (0..wire.vertices.len())
        .filter(|&v| count[v] == 1)
        .min_by(|&a, &b| {
            wire.vertices[a]
                .distance(near)
                .total_cmp(&wire.vertices[b].distance(near))
        })
        .ok_or(ExtrapolateError::NoEnd)?;
    let e = wire
        .edges
        .iter()
        .position(|x| x.start == end || x.end == end)
        .ok_or(ExtrapolateError::NoEnd)?;
    let edge = &wire.edges[e];
    let at_start = edge.start == end;
    let t = if at_start { edge.t0 } else { edge.t1 };
    let p = wire.vertices[end];
    let d1 = edge.curve.d1(t);
    let d2 = edge.curve.d2(t);
    let speed = d1.length();
    if !(speed > 0.0) {
        return Err(ExtrapolateError::Degenerate);
    }
    // Out of the curve at that end.
    let w = if at_start { -d1 / speed } else { d1 / speed };
    let (bend, k) = if spec.continuity == Continuity::Curvature {
        let a = d2 - d1 * (d2.dot(d1) / (speed * speed));
        let k = a.length() / (speed * speed);
        if k > 1e-9 {
            (a.normalize(), k)
        } else {
            (DVec3::ZERO, 0.0)
        }
    } else {
        (DVec3::ZERO, 0.0)
    };
    let mut way = way(p, w, bend, k);
    if spec.continuity == Continuity::Curvature {
        way = match spec.bending {
            Bending::Even => way,
            Bending::Fading => {
                let over = reach(&spec.limit, &way).ok_or(spec.limit.missed())?;
                way.fading(over)
            }
            Bending::Own => {
                let own = Own::curve(&edge.curve, [edge.t0, edge.t1], at_start);
                way.by_itself(own.ok_or(ExtrapolateError::TooFar)?)
            }
        };
    }
    let long = reach(&spec.limit, &way).ok_or(spec.limit.missed())?;
    if !way.holds(long) {
        return Err(ExtrapolateError::TooFar);
    }
    let piece = way.piece(long);
    let mut curves: Vec<(Curve, [f64; 2])> = Vec::new();
    let mut origins = Vec::new();
    if spec.assemble {
        for (i, x) in wire.edges.iter().enumerate() {
            curves.push((x.curve.clone(), [x.t0, x.t1]));
            origins.push(ExtOrigin::Input(i));
        }
    }
    curves.push(piece);
    origins.push(ExtOrigin::Extension(0));
    let body = crate::body::wire(&curves).map_err(|_| ExtrapolateError::Degenerate)?;
    check_wire(&body).map_err(ExtrapolateError::InvalidResult)?;
    Ok(Extrapolated { body, origins })
}
