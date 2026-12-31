// SPDX-License-Identifier: AGPL-3.0-or-later
//! The offset of a sheet (Offset, Variable Offset and Rough
//! Offset; docs/design/gsd-offset-extrapolate-blend.md §1).
//!
//! Every face moves along its own outward normal (the side the sheet
//! faces) by its distance, with the topology kept: the same faces, loops,
//! edges and vertices. A **constant** face takes the exact offset of its
//! surface ([`offset_surface`]: analytic surfaces stay analytic, free-form
//! ones are fitted within a tenth of the linear tolerance). A **variable**
//! face is refitted through `S + d(S)·N`, where `d` is spread over the
//! face from the constant distances of the neighbours it shares edges
//! with, weighted by the inverse square of the distance to each such edge:
//! on a shared edge `d` is that neighbour's distance exactly and flat
//! across it, so the variable face meets both neighbours' offsets tangent
//! continuous. With a **deviation** (Rough Offset) every free-form face is
//! fitted only within it, the edges then laid on the new faces and the
//! pieces healed together across what the deviation leaves between them.
//!
//! The sheet must be tangent continuous across its inner edges (faces
//! meeting at a sharp edge have offsets that neither meet nor overlap the
//! way a sheet needs); two tangent faces need the same distance unless one
//! of them is variable.

use super::{face_box, whole_turn, Rail, FIT};
use crate::brep::{EdgeId, FaceId, Solid};
use crate::bspline::{BsplineSurface, FitTarget, KnotSpace};
use crate::check::{check_sheet, Defect};
use crate::curve::Curve;
use crate::intersect::signed_distance;
use crate::shell::offset::{check_faces, fits, iso_candidate, mapped, range_on, reversed};
use crate::shell::{offset_surface, OffsetError, SurfaceOffsetError};
use crate::surface::Surface;
use crate::tol;
use crate::transform::Transform;
use glam::{DVec2, DVec3};
use std::fmt;
use std::sync::Arc;

/// How far one face of a sheet moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FaceOffset {
    /// This distance along the face's outward normal (negative: against it).
    Constant(f64),
    /// From the constant distances of its neighbours, smoothly.
    Variable,
}

/// The offset of a sheet. Passes [`check_sheet`].
#[derive(Clone, Debug)]
pub struct OffsetSheet {
    pub sheet: Solid,
    /// For every face of the result, the face of the input it offsets.
    pub faces: Vec<FaceId>,
    /// The largest distance between a fitted face and the exact offset
    /// (0 when every face is exact or fitted within the fit tolerance).
    pub deviation: f64,
}

/// Why a sheet has no offset.
#[derive(Clone, Debug, PartialEq)]
pub enum SheetOffsetError {
    /// The input is not a valid sheet.
    InvalidInput(Vec<Defect>),
    /// One distance per face is needed.
    BadValue(&'static str),
    /// Two faces meet at a sharp edge.
    SharpEdge {
        edge: EdgeId,
        faces: [FaceId; 2],
        angle: f64,
    },
    /// Two tangent faces have different constant distances.
    DistanceJump { edge: EdgeId, faces: [FaceId; 2] },
    /// A variable face shares no edge with a constant face.
    Isolated { face: FaceId },
    /// The distance reaches a centre of curvature of the face.
    Curvature { face: FaceId, radius: f64 },
    /// The face's surface has no offset here.
    Unsupported { face: FaceId, what: &'static str },
    /// A variable or rough face could not be fitted.
    NotFitted { face: FaceId, deviation: f64 },
    /// The offset of an edge could not be found on its faces.
    Edge { edge: EdgeId },
    /// The rough pieces do not heal into one sheet.
    Heal(crate::sew::JoinError),
    /// The result is not a valid sheet.
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for SheetOffsetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SheetOffsetError::InvalidInput(d) => {
                write!(f, "invalid input sheet: {}", crate::check::said(d))
            }
            SheetOffsetError::BadValue(what) => write!(f, "bad value: {what}"),
            SheetOffsetError::SharpEdge { edge, angle, .. } => write!(
                f,
                "faces meet at a sharp edge {edge} ({:.2} degrees)",
                angle.to_degrees()
            ),
            SheetOffsetError::DistanceJump { edge, .. } => {
                write!(f, "tangent faces at edge {edge} have different offsets")
            }
            SheetOffsetError::Isolated { face } => {
                write!(f, "variable face {face} has no constant neighbour")
            }
            SheetOffsetError::Curvature { face, radius } => {
                write!(f, "the offset of face {face} passes a radius of {radius}")
            }
            SheetOffsetError::Unsupported { face, what } => write!(f, "face {face}: {what}"),
            SheetOffsetError::NotFitted { face, deviation } => {
                write!(f, "face {face} fitted within {deviation} only")
            }
            SheetOffsetError::Edge { edge } => write!(f, "no offset of edge {edge}"),
            SheetOffsetError::Heal(e) => write!(f, "the rough pieces do not heal: {e}"),
            SheetOffsetError::InvalidResult(d) => {
                write!(f, "invalid result: {}", crate::check::said(d))
            }
        }
    }
}

impl std::error::Error for SheetOffsetError {}

/// The angle above which two faces meet at a sharp edge (half a degree,
/// the default tangency threshold of a Join).
pub(crate) const SHARP: f64 = 0.5 * std::f64::consts::PI / 180.0;

/// Samples along an edge for the tangency and distance checks.
const EDGE_CHECKS: usize = 8;

/// `sheet` offset face by face: `offsets[f]` for face `f`; with
/// `deviation`, every free-form face is fitted only within it (Rough
/// Offset). See the module documentation. Passes [`check_sheet`].
pub fn offset_sheet(
    sheet: &Solid,
    offsets: &[FaceOffset],
    deviation: Option<f64>,
) -> Result<OffsetSheet, SheetOffsetError> {
    crate::diag::refused(
        module_path!(),
        "offset_sheet",
        offset_in(sheet, offsets, None, deviation),
    )
}

/// `sheet` offset by a distance of its own at every place, `by` (along the
/// outward normal): every face is refitted within the fit tolerance. Where
/// `by` jumps no surface follows it ([`SheetOffsetError::NotFitted`]).
pub fn offset_sheet_by(
    sheet: &Solid,
    by: &(dyn Fn(DVec3) -> f64 + Sync),
) -> Result<OffsetSheet, SheetOffsetError> {
    let offsets = vec![FaceOffset::Variable; sheet.faces.len()];
    crate::diag::refused(
        module_path!(),
        "offset_sheet_by",
        offset_in(sheet, &offsets, Some(by), None),
    )
}

/// A face's outward normal at the point `p` on it.
fn normal_at(sheet: &Solid, f: FaceId, p: DVec3) -> DVec3 {
    let face = &sheet.faces[f];
    face.normal(face.surface.project(p))
}

/// The distance field of every face: constant, or spread from the edges
/// a variable face shares with constant faces.
struct Distances<'a> {
    sheet: &'a Solid,
    offsets: &'a [FaceOffset],
    /// The distance at a place, for every face.
    by: Option<&'a (dyn Fn(DVec3) -> f64 + Sync)>,
    /// Per variable face, its edges to constant faces with their distance.
    sources: Vec<Vec<(EdgeId, f64)>>,
}

impl Distances<'_> {
    fn at(&self, f: FaceId, p: DVec3) -> f64 {
        if let Some(by) = self.by {
            return by(p);
        }
        match self.offsets[f] {
            FaceOffset::Constant(d) => d,
            FaceOffset::Variable => {
                let (mut num, mut den) = (0.0, 0.0);
                for &(e, d) in &self.sources[f] {
                    let edge = &self.sheet.edges[e];
                    let t = edge.curve.project_in(p, edge.t0, edge.t1);
                    let r = edge.eval(t).distance(p);
                    if r <= 1e-3 * tol::LINEAR {
                        return d;
                    }
                    let w = 1.0 / (r * r);
                    num += w * d;
                    den += w;
                }
                if den > 0.0 {
                    num / den
                } else {
                    0.0
                }
            }
        }
    }

    /// `p` on face `f` moved by the face's distance there.
    fn moved(&self, f: FaceId, p: DVec3) -> DVec3 {
        p + normal_at(self.sheet, f, p) * self.at(f, p)
    }
}

fn offset_in(
    sheet: &Solid,
    offsets: &[FaceOffset],
    by: Option<&(dyn Fn(DVec3) -> f64 + Sync)>,
    deviation: Option<f64>,
) -> Result<OffsetSheet, SheetOffsetError> {
    if offsets.len() != sheet.faces.len() {
        return Err(SheetOffsetError::BadValue("one offset per face"));
    }
    if offsets
        .iter()
        .any(|o| matches!(o, FaceOffset::Constant(d) if !d.is_finite()))
    {
        return Err(SheetOffsetError::BadValue("the distance is not a number"));
    }
    if let Some(dev) = deviation {
        if !(dev.is_finite() && dev > FIT) {
            return Err(SheetOffsetError::BadValue("the deviation must be positive"));
        }
    }
    check_sheet(sheet).map_err(SheetOffsetError::InvalidInput)?;
    // Tangency across every inner edge, and the distances on both sides.
    let mut sources: Vec<Vec<(EdgeId, f64)>> = vec![Vec::new(); sheet.faces.len()];
    for (e, edge) in sheet.edges.iter().enumerate() {
        let faces = sheet.edge_faces(e);
        if faces.len() < 2 || edge.seam || faces[0] == faces[1] {
            continue;
        }
        let (a, b) = (faces[0], faces[1]);
        for k in 0..=EDGE_CHECKS {
            let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / EDGE_CHECKS as f64);
            let angle = normal_at(sheet, a, p).angle_between(normal_at(sheet, b, p));
            if !(angle <= SHARP) {
                return Err(SheetOffsetError::SharpEdge {
                    edge: e,
                    faces: [a, b],
                    angle,
                });
            }
        }
        match (offsets[a], offsets[b]) {
            (FaceOffset::Constant(da), FaceOffset::Constant(db)) => {
                if (da - db).abs() > tol::LINEAR {
                    return Err(SheetOffsetError::DistanceJump {
                        edge: e,
                        faces: [a, b],
                    });
                }
            }
            (FaceOffset::Variable, FaceOffset::Constant(d)) => sources[a].push((e, d)),
            (FaceOffset::Constant(d), FaceOffset::Variable) => sources[b].push((e, d)),
            (FaceOffset::Variable, FaceOffset::Variable) => {}
        }
    }
    for (f, o) in offsets.iter().enumerate() {
        if by.is_none() && *o == FaceOffset::Variable && sources[f].is_empty() {
            return Err(SheetOffsetError::Isolated { face: f });
        }
    }
    let field = Distances {
        sheet,
        offsets,
        by,
        sources,
    };
    // The new surface of every face.
    let mut surfaces: Vec<Surface> = Vec::with_capacity(sheet.faces.len());
    let mut worst: f64 = 0.0;
    for (f, face) in sheet.faces.iter().enumerate() {
        let free_form = matches!(
            face.surface,
            Surface::Bspline(_) | Surface::Sweep(_) | Surface::Extrusion(_)
        );
        let surface = match offsets[f] {
            FaceOffset::Constant(d)
                if !(free_form && deviation.is_some())
                    && !matches!(face.surface, Surface::Extrusion(_)) =>
            {
                // Cells of one surface have one offset, and fitting it is what
                // takes the time.
                let same = |g: &usize| {
                    offsets[*g] == offsets[f]
                        && sheet.faces[*g].reversed == face.reversed
                        && sheet.faces[*g].surface == face.surface
                };
                match (free_form && by.is_none())
                    .then(|| (0..f).find(same))
                    .flatten()
                {
                    Some(g) => surfaces[g].clone(),
                    None => exact(face, f, d)?,
                }
            }
            _ => {
                let (s, off) = refit(&field, f, deviation.unwrap_or(FIT))?;
                worst = worst.max(off);
                s
            }
        };
        surfaces.push(surface);
    }
    // Faces must not fold: the boundary moved lands on the new surface
    // with its normal kept (constant faces; a refit face checks its fit).
    let along: Vec<f64> = sheet
        .faces
        .iter()
        .zip(offsets)
        .map(|(face, o)| match o {
            FaceOffset::Constant(d) if deviation.is_none() => {
                if face.reversed {
                    -d
                } else {
                    *d
                }
            }
            _ => 0.0,
        })
        .collect();
    check_faces(sheet, &along, &surfaces).map_err(|e| match e {
        OffsetError::Curvature { face, radius } => SheetOffsetError::Curvature { face, radius },
        _ => SheetOffsetError::Curvature {
            face: 0,
            radius: 0.0,
        },
    })?;
    if deviation.is_some() {
        return rough(sheet, &field, surfaces, worst);
    }
    let mut out = sheet.clone();
    for (f, s) in surfaces.iter().enumerate() {
        out.faces[f].surface = s.clone();
    }
    // Vertices: moved by the first face around them; every other face
    // must agree (a distance jump at a vertex otherwise).
    for v in 0..sheet.vertices.len() {
        let p = sheet.vertices[v];
        let faces = sheet.vertex_faces(v);
        let Some(&first) = faces.first() else {
            continue;
        };
        let q = field.moved(first, p);
        for &g in &faces[1..] {
            if field.moved(g, p).distance(q) > tol::LINEAR {
                return Err(SheetOffsetError::DistanceJump {
                    edge: edge_at(sheet, v).unwrap_or(0),
                    faces: [first, g],
                });
            }
        }
        out.vertices[v] = q;
    }
    for e in 0..sheet.edges.len() {
        let (curve, t0, t1) =
            offset_edge(sheet, &out, &field, e).ok_or(SheetOffsetError::Edge { edge: e })?;
        let edge = &mut out.edges[e];
        edge.curve = curve;
        edge.t0 = t0;
        edge.t1 = t1;
    }
    check_sheet(&out).map_err(SheetOffsetError::InvalidResult)?;
    Ok(OffsetSheet {
        faces: (0..out.faces.len()).collect(),
        sheet: out,
        deviation: worst,
    })
}

/// An edge at vertex `v`.
fn edge_at(sheet: &Solid, v: usize) -> Option<EdgeId> {
    sheet.edges.iter().position(|e| e.start == v || e.end == v)
}

/// The exact offset of a constant face's surface.
fn exact(face: &crate::brep::Face, f: FaceId, d: f64) -> Result<Surface, SheetOffsetError> {
    let along = if face.reversed { -d } else { d };
    offset_surface(&face.surface, along).map_err(|e| match e {
        SurfaceOffsetError::Unsupported(what) => SheetOffsetError::Unsupported { face: f, what },
        SurfaceOffsetError::Vanishes { radius } => SheetOffsetError::Curvature { face: f, radius },
    })
}

/// Face `f` refitted through its points moved by the distance field,
/// within `tolerance`, on the parameters of its own surface over the box
/// of its loops; and the deviation reached.
fn refit(field: &Distances, f: FaceId, tolerance: f64) -> Result<(Surface, f64), SheetOffsetError> {
    let face = &field.sheet.faces[f];
    let b = face_box(field.sheet, f).ok_or(SheetOffsetError::Unsupported {
        face: f,
        what: "the face's loops have no parameter box",
    })?;
    if whole_turn(&face.surface, b) {
        return Err(SheetOffsetError::Unsupported {
            face: f,
            what: "a face around a whole turn cannot be refitted",
        });
    }
    let s = &face.surface;
    // The distance moves the point along the face's outward normal.
    let sign = if face.reversed { -1.0 } else { 1.0 };
    let point = |uv: DVec2| {
        let p = s.eval(uv);
        p + s.normal(uv) * sign * field.at(f, p)
    };
    let target = FitTarget {
        point: &point,
        weight: None,
    };
    // A fold: the moved points turn back against the normal.
    for i in 0..=8 {
        for j in 0..=8 {
            let uv = DVec2::new(
                b[0][0] + (b[0][1] - b[0][0]) * i as f64 / 8.0,
                b[1][0] + (b[1][1] - b[1][0]) * j as f64 / 8.0,
            );
            let h = 1e-4 * (b[0][1] - b[0][0]).min(b[1][1] - b[1][0]);
            let du = point(uv + DVec2::new(h, 0.0)) - point(uv - DVec2::new(h, 0.0));
            let dv = point(uv + DVec2::new(0.0, h)) - point(uv - DVec2::new(0.0, h));
            let n = du.cross(dv);
            if !(n.dot(s.normal(uv)) > 0.0) {
                return Err(SheetOffsetError::Curvature {
                    face: f,
                    radius: field.at(f, s.eval(uv)).abs(),
                });
            }
        }
    }
    let not_fitted = |deviation| SheetOffsetError::NotFitted { face: f, deviation };
    let su = KnotSpace::uniform(3, b[0][0], b[0][1], 4, false).map_err(|_| not_fitted(0.0))?;
    let sv = KnotSpace::uniform(3, b[1][0], b[1][1], 4, false).map_err(|_| not_fitted(0.0))?;
    match BsplineSurface::approximate(&target, su, sv, tolerance) {
        Ok(fit) => Ok((
            Surface::Bspline(Arc::new(fit.surface)),
            if tolerance > FIT { fit.deviation } else { 0.0 },
        )),
        Err(crate::bspline::BsplineError::NotWithinTolerance { deviation }) => {
            Err(not_fitted(deviation))
        }
        Err(_) => Err(not_fitted(f64::INFINITY)),
    }
}

/// The new curve and range of edge `e`: the old kind through the new
/// vertices, an iso-curve of a refitted face, the old curve moved when
/// its faces are planar there, or a curve fitted through the moved
/// points; whichever lies on every new face of the edge.
fn offset_edge(
    sheet: &Solid,
    out: &Solid,
    field: &Distances,
    e: EdgeId,
) -> Option<(Curve, f64, f64)> {
    let edge = &sheet.edges[e];
    let faces = sheet.edge_faces(e);
    let fa = *faces.first()?;
    let fb = *faces.last()?;
    let (sa, sb) = (&out.faces[fa].surface, &out.faces[fb].surface);
    let (a, b) = (out.vertices[edge.start], out.vertices[edge.end]);
    let closed = edge.is_closed();
    let old_dir = edge.curve.d1(edge.t0).normalize_or_zero();
    let accept = |curve: Curve| -> Option<(Curve, f64, f64)> {
        let curve = if curve.d1(curve.project(a)).dot(old_dir) < 0.0 {
            reversed(&curve)
        } else {
            curve
        };
        let range = range_on(&curve, a, b, closed)?;
        fits(&curve, range, a, b, sa, sb).then_some((curve, range[0], range[1]))
    };
    if let Some(c) = mapped(&edge.curve, a).and_then(accept) {
        return Some(c);
    }
    for f in [fa, fb] {
        if let Some(c) =
            iso_candidate(&sheet.faces[f].surface, &out.faces[f].surface, edge).and_then(accept)
        {
            return Some(c);
        }
    }
    // Every point moved by one vector (planar faces): the old curve moved.
    let moved = |t: f64| field.moved(fa, edge.eval(t));
    let shift = moved(edge.t0) - edge.eval(edge.t0);
    let rigid = (0..=EDGE_CHECKS).all(|k| {
        let t = edge.t0 + (edge.t1 - edge.t0) * k as f64 / EDGE_CHECKS as f64;
        (moved(t) - edge.eval(t)).distance(shift) <= 1e-3 * tol::LINEAR
    });
    if rigid {
        let c = edge.curve.transformed(&Transform::translation(shift));
        if fits(&c, [edge.t0, edge.t1], a, b, sa, sb) {
            return Some((c, edge.t0, edge.t1));
        }
    }
    let surfaces = [fa, fb].map(|f| &sheet.faces[f].surface);
    let rail = Rail::new(edge, &surfaces[..if fa == fb { 1 } else { 2 }])?;
    let fitted = rail.moved(&|p| field.moved(fa, p))?;
    let dom = fitted.domain();
    let c = Curve::Bspline(Arc::new(fitted));
    fits(&c, dom, a, b, sa, sb).then_some((c, dom[0], dom[1]))
}

/// Rough Offset: every face on its new surface as a sheet of its own (its
/// edges laid on that surface), the pieces healed into one sheet.
fn rough(
    sheet: &Solid,
    field: &Distances,
    surfaces: Vec<Surface>,
    worst: f64,
) -> Result<OffsetSheet, SheetOffsetError> {
    let mut pieces = Vec::with_capacity(sheet.faces.len());
    for f in 0..sheet.faces.len() {
        let one = crate::body::extract_faces(sheet, &[f])
            .map_err(|_| SheetOffsetError::Unsupported {
                face: f,
                what: "the face is not a sheet of its own",
            })?
            .sheet;
        let mut piece = one.clone();
        piece.faces[0].surface = surfaces[f].clone();
        let s = &surfaces[f];
        // A point moved, then laid on the new surface.
        let on = |p: DVec3| {
            let q = field.moved(f, p);
            q - s.normal(s.project(q)) * signed_distance(s, q)
        };
        for v in 0..one.vertices.len() {
            piece.vertices[v] = on(one.vertices[v]);
        }
        for e in 0..one.edges.len() {
            let edge = &one.edges[e];
            let c = Rail::new(edge, &[&one.faces[0].surface])
                .and_then(|rail| rail.moved(&on))
                .ok_or(SheetOffsetError::Edge { edge: e })?;
            let dom = c.domain();
            let new = &mut piece.edges[e];
            new.curve = Curve::Bspline(Arc::new(c));
            new.t0 = dom[0];
            new.t1 = dom[1];
        }
        check_sheet(&piece).map_err(SheetOffsetError::InvalidResult)?;
        pieces.push(piece);
    }
    if pieces.len() == 1 {
        return Ok(OffsetSheet {
            sheet: pieces.remove(0),
            faces: vec![0],
            deviation: worst,
        });
    }
    let refs: Vec<&Solid> = pieces.iter().collect();
    let options = crate::sew::JoinOptions {
        distance: (3.0 * worst)
            .max(crate::sew::JoinOptions::default().distance)
            .min(crate::sew::MAX_MERGE_DISTANCE),
        ..crate::sew::JoinOptions::default()
    };
    let healed = crate::heal::heal(&refs, &options, &[]).map_err(SheetOffsetError::Heal)?;
    check_sheet(&healed.body).map_err(SheetOffsetError::InvalidResult)?;
    Ok(OffsetSheet {
        faces: healed.faces.iter().map(|&(k, _)| k).collect(),
        sheet: healed.body,
        deviation: worst,
    })
}
