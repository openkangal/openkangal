// SPDX-License-Identifier: AGPL-3.0-or-later
//! Offsets of surfaces, and of whole solids with their topology kept
//! (docs/design/shell.md §2–3).
//!
//! [`offset_surface`] moves a surface along its normal: the offset of a
//! plane, cylinder, cone, sphere or ring torus is exactly a surface of the
//! same type (same frame, another radius or origin). The offset of a
//! free-form face (a B-spline or a swept fillet surface) has no exact form:
//! it is sampled and fitted by a B-spline surface within
//! [`OFFSET_TOLERANCE`](crate::bspline::OFFSET_TOLERANCE) (a tenth of the
//! linear tolerance, so the fitted face meets its neighbours' offsets
//! within the modelling tolerance), with the same parameters as the
//! original (docs/design/surface-fitting.md §5). A spline extrusion stays an
//! extrusion ([`super::spline_offset`]).
//!
//! [`offset_solid`] moves every face of a solid by its own distance along its
//! outward normal and rebuilds the solid with the **same topology**: the same
//! faces, loops, edges and vertices, new surfaces, new edge curves where the
//! offset faces meet, new vertex positions where they meet in a point. The
//! offset faces meet at sharp edges (they are extended and intersected, the usual
//! shell walls), never rounded. When the offset would change the
//! topology (a face vanishes, walls cross, a convex round smaller than the
//! distance turns inside out), it is an error.

use super::gapped::{self, Slack};
use super::spline_offset::{offset_extrusion, radius_at};
use super::steps::{split, tangent_edge, Stepped};
use crate::brep::{BodyKind, Edge, EdgeId, FaceId, Solid, VertexId};
use crate::bspline::{offset_sweep, FittedSurface, OffsetFitError};
use crate::check::{check_sheet, check_solid, check_solid_deep, Defect};
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::intersect::{signed_distance, surface_surface, Aabb, IsectGeom};
use crate::parallel::{map_if, worth_threads};
use crate::revolved_sweep;
use crate::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use crate::tol;
use glam::{DMat3, DVec2, DVec3};
use std::f64::consts::PI;
use std::fmt;
use std::sync::Arc;

/// Why a surface has no offset by the asked distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SurfaceOffsetError {
    /// The surface has no offset here (a free-form offset that could not be
    /// fitted).
    Unsupported(&'static str),
    /// The distance reaches a centre of curvature: a round of `radius`
    /// shrinks to nothing or turns inside out.
    Vanishes { radius: f64 },
}

/// `s` moved by `d` along its surface normal (not the face's outward
/// normal: a caller with a reversed face passes `−d`). Exact for the
/// analytic surfaces; fitted within
/// [`OFFSET_TOLERANCE`](crate::bspline::OFFSET_TOLERANCE) for spline
/// extrusions, B-spline and swept surfaces, refused where the distance reaches a radius of
/// curvature.
pub fn offset_surface(s: &Surface, d: f64) -> Result<Surface, SurfaceOffsetError> {
    let min = 10.0 * tol::LINEAR;
    Ok(match s {
        Surface::Plane(p) => {
            let mut p = *p;
            p.origin += p.normal() * d;
            Surface::Plane(p)
        }
        Surface::Cylinder(c) => {
            let radius = c.radius + d;
            if radius <= min {
                return Err(SurfaceOffsetError::Vanishes { radius: c.radius });
            }
            Surface::Cylinder(Cylinder { radius, ..*c })
        }
        Surface::Cone(c) => {
            // P + d·n with n = cos α·e − sin α·Z lies on the cone of the same
            // frame and half angle whose radius at v = 0 is r + d / cos α.
            let mut radius = c.radius + d / c.half_angle.cos();
            let mut frame = c.frame;
            if radius < 0.0 {
                // Keep the radius at v = 0 non-negative: put the origin at
                // the new apex.
                let v0 = -radius / c.half_angle.tan();
                frame.origin += frame.z * v0;
                radius = 0.0;
            }
            Surface::Cone(Cone {
                frame,
                radius,
                half_angle: c.half_angle,
            })
        }
        Surface::Sphere(sp) => {
            let radius = sp.radius + d;
            if radius <= min {
                return Err(SurfaceOffsetError::Vanishes { radius: sp.radius });
            }
            Surface::Sphere(Sphere { radius, ..*sp })
        }
        Surface::Torus(t) => {
            let minor = t.minor + d;
            if minor <= min {
                return Err(SurfaceOffsetError::Vanishes { radius: t.minor });
            }
            if t.major - minor <= min {
                return Err(SurfaceOffsetError::Vanishes {
                    radius: t.major - t.minor,
                });
            }
            Surface::Torus(Torus { minor, ..*t })
        }
        Surface::Extrusion(x) => Surface::Extrusion(offset_extrusion(x, d)?),
        Surface::Sweep(sw) => match revolved_sweep::offset(sw, d) {
            Some(revolved_sweep::Offset::To(s)) => Surface::Sweep(Arc::new(s)),
            Some(revolved_sweep::Offset::Vanishes(radius)) => {
                return Err(SurfaceOffsetError::Vanishes { radius })
            }
            None => fitted(offset_sweep(sw, d))?,
        },
        Surface::Bspline(b) => fitted(b.offset(d))?,
    })
}

/// A fitted offset as a surface.
fn fitted(fit: Result<FittedSurface, OffsetFitError>) -> Result<Surface, SurfaceOffsetError> {
    match fit {
        Ok(f) => Ok(Surface::Bspline(Arc::new(f.surface))),
        Err(OffsetFitError::Vanishes { radius }) => Err(SurfaceOffsetError::Vanishes { radius }),
        Err(OffsetFitError::NotFitted { .. }) => Err(SurfaceOffsetError::Unsupported(
            "the offset of a free-form face could not be fitted",
        )),
    }
}

/// Why a solid could not be offset with its topology kept.
#[derive(Clone, Debug, PartialEq)]
pub enum OffsetError {
    /// The face's surface has no offset (one that could not be fitted).
    UnsupportedSurface { face: FaceId, what: &'static str },
    /// The distance of the face reaches a centre of curvature: a convex
    /// round of `radius` smaller than the distance would vanish.
    Curvature { face: FaceId, radius: f64 },
    /// Two tangent faces meeting at `edge` are offset by different
    /// distances: their offsets never meet.
    TangentFaces { edge: EdgeId, faces: [FaceId; 2] },
    /// The offset faces around `vertex` do not meet in one point.
    Vertex {
        vertex: VertexId,
        faces: Vec<FaceId>,
    },
    /// The offset faces of `edge` do not meet along a curve through its
    /// offset vertices.
    Edge {
        edge: EdgeId,
        faces: [FaceId; 2],
        what: &'static str,
    },
    /// The offset turns faces inside out or makes walls cross: the
    /// distance is too large for these faces (they would vanish, or other
    /// walls are closer than it).
    DoesNotFit { faces: Vec<FaceId> },
    /// The input already has an edge of `length` (shorter than
    /// [`SHORT_EDGE`]) between `faces`, left by an earlier feature (a
    /// fillet ending at a tangent join); its offset vanishes or turns.
    /// Not a matter of the distance: the input needs repairing.
    ShortEdge {
        edge: EdgeId,
        faces: [FaceId; 2],
        length: f64,
    },
}

/// Input edges shorter than this cannot be offset reliably: their offset
/// may fall below the linear tolerance or turn with rounding.
pub const SHORT_EDGE: f64 = 1e3 * tol::LINEAR;

/// How far a new vertex or edge may lie from the offset faces it joins:
/// inside the modelling tolerance, and wide enough for two faces that were
/// each fitted within a tenth of it and meet tangentially (the halves of a
/// lofted body).
pub(crate) const CLOSE: f64 = 0.5 * tol::LINEAR;

impl fmt::Display for OffsetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OffsetError::UnsupportedSurface { face, what } => write!(f, "face {face}: {what}"),
            OffsetError::Curvature { face, radius } => {
                write!(f, "face {face}: the thickness reaches its radius {radius}")
            }
            OffsetError::TangentFaces { faces, .. } => write!(
                f,
                "tangent faces {} and {} have different thicknesses",
                faces[0], faces[1]
            ),
            OffsetError::Vertex { vertex, .. } => {
                write!(f, "the offset faces at vertex {vertex} do not meet")
            }
            OffsetError::Edge { faces, what, .. } => {
                write!(f, "faces {} and {}: {what}", faces[0], faces[1])
            }
            OffsetError::DoesNotFit { faces } => {
                write!(f, "the offset does not fit at faces {faces:?}")
            }
            OffsetError::ShortEdge { faces, length, .. } => write!(
                f,
                "faces {} and {} meet along an edge only {length:.1e} long",
                faces[0], faces[1]
            ),
        }
    }
}

impl std::error::Error for OffsetError {}

/// The faces a defect of the offset solid involves.
pub(crate) fn defect_faces(s: &Solid, defects: &[Defect]) -> Vec<FaceId> {
    let mut faces = Vec::new();
    for d in defects {
        match d {
            Defect::FacesCross { a, b } => faces.extend([*a, *b]),
            Defect::LoopOrientation { face, .. }
            | Defect::LoopParameters { face, .. }
            | Defect::InnerLoopOutside { face, .. }
            | Defect::LoopsCross { face }
            | Defect::ZeroAreaFace { face }
            | Defect::EdgeOffSurface { face, .. }
            | Defect::EdgeThroughPole { face, .. } => faces.push(*face),
            Defect::DegenerateEdge { edge, .. }
            | Defect::BadRange { edge }
            | Defect::VertexOffCurve { edge, .. } => faces.extend(s.edge_faces(*edge)),
            Defect::ShellOrientation { shell, .. } => {
                faces.extend(s.shells.get(*shell).map_or(&[][..], |sh| &sh.faces[..]))
            }
            _ => {}
        }
    }
    faces.sort_unstable();
    faces.dedup();
    faces
}

/// `solid` with face `f` moved by `distances[f]` along its outward normal
/// (positive: out of the material), same topology. Passes
/// [`check_solid_deep`] (the offset faces do not cross each other).
pub fn offset_solid(solid: &Solid, distances: &[f64]) -> Result<Solid, OffsetError> {
    crate::diag::refused(
        module_path!(),
        "offset_solid",
        offset_solid_in(solid, distances),
    )
}

/// [`offset_solid`] without the log line of a refusal.
fn offset_solid_in(solid: &Solid, distances: &[f64]) -> Result<Solid, OffsetError> {
    let (along, surfaces) = moved_surfaces(solid, distances)?;
    check_tangent_edges(solid, distances)?;
    rebuild(solid, &along, &surfaces)
}

/// An offset solid with step walls between its tangent faces.
#[derive(Clone, Debug, PartialEq)]
pub struct OffsetSteps {
    /// The faces of the input in their order, then one face per step.
    pub solid: Solid,
    /// For every step, the two input faces it stands between: the one moved
    /// further out first.
    pub steps: Vec<[FaceId; 2]>,
}

/// [`offset_solid`] where tangent faces may move by different distances: a
/// wall along their common normals joins them there (docs/design/shell.md
/// §1.3), so the result has the topology of the input and those walls.
pub fn offset_solid_stepped(solid: &Solid, distances: &[f64]) -> Result<OffsetSteps, OffsetError> {
    crate::diag::refused(
        module_path!(),
        "offset_solid_stepped",
        offset_steps_in(solid, distances),
    )
}

fn offset_steps_in(solid: &Solid, distances: &[f64]) -> Result<OffsetSteps, OffsetError> {
    let (mut along, mut surfaces) = moved_surfaces(solid, distances)?;
    let split = split(solid, distances).map_err(|e| OffsetError::TangentFaces {
        edge: e.edge,
        faces: e.faces,
    })?;
    let Some(Stepped { solid: base, steps }) = split else {
        return Ok(OffsetSteps {
            solid: rebuild(solid, &along, &surfaces)?,
            steps: Vec::new(),
        });
    };
    let n = solid.faces.len();
    for wall in &base.faces[n..] {
        along.push(0.0);
        surfaces.push(wall.surface.clone());
    }
    let solid = rebuild(&base, &along, &surfaces).map_err(|e| step_error(e, n, &steps))?;
    Ok(OffsetSteps { solid, steps })
}

/// `e` with every step face named by the input faces it stands between
/// (the faces from `n` on are the steps').
fn step_error(e: OffsetError, n: usize, steps: &[[FaceId; 2]]) -> OffsetError {
    let named = |faces: &[FaceId]| {
        let mut out: Vec<FaceId> = faces
            .iter()
            .flat_map(|&f| match f.checked_sub(n) {
                Some(k) => steps[k].to_vec(),
                None => vec![f],
            })
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    };
    match e {
        OffsetError::Vertex { vertex, faces } => OffsetError::Vertex {
            vertex,
            faces: named(&faces),
        },
        OffsetError::DoesNotFit { faces } => OffsetError::DoesNotFit {
            faces: named(&faces),
        },
        OffsetError::Edge { edge, faces, what } if faces.iter().any(|&f| f >= n) => {
            let all = named(&faces);
            OffsetError::Edge {
                edge,
                faces: [all[0], all[all.len() - 1]],
                what,
            }
        }
        OffsetError::ShortEdge { faces, .. } if faces.iter().any(|&f| f >= n) => {
            OffsetError::DoesNotFit {
                faces: named(&faces),
            }
        }
        other => other,
    }
}

/// Every face's distance along its surface normal, and its surface moved by
/// it.
pub(super) fn moved_surfaces(
    solid: &Solid,
    distances: &[f64],
) -> Result<(Vec<f64>, Vec<Surface>), OffsetError> {
    assert_eq!(distances.len(), solid.faces.len());
    // Signed distance along each face's surface normal.
    let along: Vec<f64> = solid
        .faces
        .iter()
        .zip(distances)
        .map(|(f, &d)| if f.reversed { -d } else { d })
        .collect();
    let mut surfaces = Vec::with_capacity(solid.faces.len());
    for (f, face) in solid.faces.iter().enumerate() {
        match offset_surface(&face.surface, along[f]) {
            Ok(s) => surfaces.push(s),
            Err(SurfaceOffsetError::Unsupported(what)) => {
                return Err(OffsetError::UnsupportedSurface { face: f, what })
            }
            Err(SurfaceOffsetError::Vanishes { radius }) => {
                return Err(OffsetError::Curvature { face: f, radius })
            }
        }
    }
    check_faces(solid, &along, &surfaces)?;
    Ok((along, surfaces))
}

/// `solid` with every face on its surface of `surfaces` (face `f` moved by
/// `along[f]` along its surface normal from where it was): new vertex
/// positions where the surfaces meet, new edge curves, same topology;
/// checked like an offset. A sheet keeps its topology too, its free edges
/// moved along the normals of their faces ([`super::border`]). With `along`
/// zero it fits a solid whose
/// topology was changed to its surfaces (faces left out, their neighbours
/// extended: [`super::ignore`]).
pub(crate) fn rebuild(
    solid: &Solid,
    along: &[f64],
    surfaces: &[Surface],
) -> Result<Solid, OffsetError> {
    let slack = Slack::of(solid);
    let vertices = offset_vertices(solid, along, surfaces, &slack)?;
    let mut out = solid.clone();
    for (f, s) in surfaces.iter().enumerate() {
        out.faces[f].surface = s.clone();
    }
    out.vertices = vertices;
    let uses = solid.edge_use_counts();
    let moved = map_if(worth_threads(solid), solid.edges.len(), |e| {
        crate::interrupt::stopped();
        let new = if uses[e] == 1 && !solid.edges[e].seam {
            super::border::border_edge(solid, e, surfaces, along, &out.vertices)
        } else {
            offset_edge(solid, e, surfaces, along, &out.vertices, slack.edge(e))
        };
        new.map_err(|err| short_edge(solid, e).unwrap_or(err))
    });
    for (e, moved) in moved.into_iter().enumerate() {
        let (curve, t0, t1) = moved?;
        let edge = &mut out.edges[e];
        edge.curve = curve;
        edge.t0 = t0;
        edge.t1 = t1;
        edge.gap = 0.0;
        if slack.is_open(e) {
            let ends = [out.vertices[edge.start], out.vertices[edge.end]];
            let faces = solid.edge_faces(e);
            let beside = [faces[0], faces[faces.len() - 1]].map(|f| &surfaces[f]);
            edge.gap = gapped::gap(gapped::off(&edge.curve, [t0, t1], ends, beside));
        }
    }
    let fail = |defects: Vec<Defect>| {
        let short = defects.iter().find_map(|d| match d {
            Defect::DegenerateEdge { edge, .. } => short_edge(solid, *edge),
            _ => None,
        });
        short.unwrap_or_else(|| OffsetError::DoesNotFit {
            faces: defect_faces(&out, &defects),
        })
    };
    if solid.kind() == Some(BodyKind::Sheet) {
        check_sheet(&out).map_err(fail)?;
        return Ok(out);
    }
    check_solid(&out).map_err(fail)?;
    check_solid_deep(&out).map_err(fail)?;
    Ok(out)
}

/// The error of input edge `e` when it is already shorter than
/// [`SHORT_EDGE`]: a failure at such an edge comes from the input, not
/// from the distance.
fn short_edge(solid: &Solid, e: EdgeId) -> Option<OffsetError> {
    let edge = solid.edges.get(e)?;
    let pts: Vec<DVec3> = (0..=8)
        .map(|k| edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / 8.0))
        .collect();
    let length: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    if length >= SHORT_EDGE || edge.start == edge.end {
        return None;
    }
    let faces = solid.edge_faces(e);
    let a = *faces.first()?;
    let b = *faces.get(1).unwrap_or(&a);
    Some(OffsetError::ShortEdge {
        edge: e,
        faces: [a, b],
        length,
    })
}

/// Points of face `f` where its curvature is checked: its vertices and
/// points along its edges.
fn face_samples(solid: &Solid, f: FaceId) -> Vec<DVec3> {
    let mut out = Vec::new();
    for ce in solid.faces[f].loops.iter().flatten() {
        let e = &solid.edges[ce.edge];
        for k in 0..4 {
            let p = e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 4.0);
            // The point of the face beside an edge that lies off it.
            let off = e.gap > 0.0;
            out.push(if off {
                solid.faces[f].surface.closest(p).1
            } else {
                p
            });
        }
    }
    out
}

/// Every boundary point of every face, moved along its normal, lands on the
/// offset surface with the normal kept: the offset does not pass a centre
/// of curvature of the face (a cone shrinking past its axis, a torus whose
/// inner side turns over).
pub(crate) fn check_faces(
    solid: &Solid,
    along: &[f64],
    surfaces: &[Surface],
) -> Result<(), OffsetError> {
    for (f, face) in solid.faces.iter().enumerate() {
        if matches!(face.surface, Surface::Plane(_)) || along[f] == 0.0 {
            continue;
        }
        for p in face_samples(solid, f) {
            let uv = face.surface.project(p);
            if face.surface.pole_at(p, 10.0 * tol::LINEAR).is_some() {
                continue;
            }
            let n = face.surface.normal(uv);
            let q = p + n * along[f];
            let new = &surfaces[f];
            let m = new.normal(new.project(q));
            if new.distance(q) > tol::LINEAR || m.dot(n) < 0.5 {
                return Err(OffsetError::Curvature {
                    face: f,
                    radius: local_radius(&face.surface, uv),
                });
            }
        }
    }
    Ok(())
}

/// The smallest radius of curvature of `s` at `uv` (infinite for a plane).
fn local_radius(s: &Surface, uv: DVec2) -> f64 {
    match s {
        Surface::Plane(_) => f64::INFINITY,
        Surface::Cylinder(c) => c.radius,
        Surface::Sphere(sp) => sp.radius,
        Surface::Cone(c) => c.radius_at(uv.y).abs() / c.half_angle.cos(),
        Surface::Torus(t) => {
            let cv = uv.y.cos();
            let other = if cv.abs() > tol::PARAM {
                ((t.major + t.minor * cv) / cv).abs()
            } else {
                f64::INFINITY
            };
            t.minor.min(other)
        }
        Surface::Extrusion(x) => radius_at(x, uv.x),
        Surface::Sweep(sw) => {
            let [su, sv] = sw.d1(uv);
            let [suu, suv, svv] = sw.d2(uv);
            let n = sw.normal(uv);
            let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
            let det = e * g - f * f;
            if !det.is_finite() || det <= 0.0 {
                return f64::INFINITY;
            }
            let (l, m, nn) = (suu.dot(n), suv.dot(n), svv.dot(n));
            let k = (l * nn - m * m) / det;
            let h = (e * nn - 2.0 * f * m + g * l) / (2.0 * det);
            let kmax = h.abs() + (h * h - k).max(0.0).sqrt();
            if kmax > 0.0 {
                1.0 / kmax
            } else {
                f64::INFINITY
            }
        }
        Surface::Bspline(b) => match b.curvatures(uv) {
            Some((k1, k2)) if k1.abs().max(k2.abs()) > 0.0 => 1.0 / k1.abs().max(k2.abs()),
            _ => f64::INFINITY,
        },
    }
}

/// Two faces tangent along an edge must be offset by the same distance:
/// otherwise their offsets are parallel and never meet.
pub(super) fn check_tangent_edges(solid: &Solid, distances: &[f64]) -> Result<(), OffsetError> {
    for (e, edge) in solid.edges.iter().enumerate() {
        if edge.seam {
            continue;
        }
        let faces = solid.edge_faces(e);
        let [a, b] = [faces[0], faces[faces.len() - 1]];
        if (distances[a] - distances[b]).abs() <= tol::LINEAR {
            continue;
        }
        if tangent_edge(solid, e, a, b) {
            return Err(OffsetError::TangentFaces {
                edge: e,
                faces: [a, b],
            });
        }
    }
    Ok(())
}

// ---- vertices -----------------------------------------------------------------

/// The eigenvalues and unit eigenvectors of a symmetric 3×3 matrix (cyclic
/// Jacobi rotations).
pub(super) fn eigen_sym(m: DMat3) -> ([f64; 3], [DVec3; 3]) {
    let mut a = m.to_cols_array_2d();
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off < 1e-300 {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in &mut a {
                let (akp, akq) = (row[p], row[q]);
                row[p] = c * akp - s * akq;
                row[q] = s * akp + c * akq;
            }
            let (rp, rq) = (a[p], a[q]);
            a[p] = std::array::from_fn(|k| c * rp[k] - s * rq[k]);
            a[q] = std::array::from_fn(|k| s * rp[k] + c * rq[k]);
            for row in &mut v {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let vec = |k: usize| DVec3::new(v[0][k], v[1][k], v[2][k]);
    ([a[0][0], a[1][1], a[2][2]], [vec(0), vec(1), vec(2)])
}

/// The least-squares solution of minimal norm of `Σ g gᵀ x = Σ g r` over
/// the rows `(g, r)`: directions the rows do not constrain (parallel
/// normals of tangent faces) are left at 0.
pub(crate) fn solve_rows(rows: &[(DVec3, f64)]) -> DVec3 {
    let mut m = DMat3::ZERO;
    let mut b = DVec3::ZERO;
    for &(g, r) in rows {
        m += DMat3::from_cols(g * g.x, g * g.y, g * g.z);
        b += g * r;
    }
    let (values, vectors) = eigen_sym(m);
    let max = values.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    let mut x = DVec3::ZERO;
    for k in 0..3 {
        if max > 0.0 && values[k].abs() > 1e-10 * max {
            x += vectors[k] * (vectors[k].dot(b) / values[k]);
        }
    }
    x
}

/// The faces around vertex `v`, each once.
fn faces_at(solid: &Solid, v: VertexId) -> Vec<FaceId> {
    solid.vertex_faces(v)
}

/// The new position of every vertex: where the offset surfaces of its faces
/// meet, found by Gauss–Newton from the linear prediction.
fn offset_vertices(
    solid: &Solid,
    along: &[f64],
    surfaces: &[Surface],
    slack: &Slack,
) -> Result<Vec<DVec3>, OffsetError> {
    let mut edges_at: Vec<Vec<EdgeId>> = vec![Vec::new(); solid.vertices.len()];
    for (e, edge) in solid.edges.iter().enumerate() {
        edges_at[edge.start].push(e);
        if edge.end != edge.start {
            edges_at[edge.end].push(e);
        }
    }
    let mut out = Vec::with_capacity(solid.vertices.len());
    for (v, &p) in solid.vertices.iter().enumerate() {
        let faces = faces_at(solid, v);
        let close = slack.vertex(v);
        let fail = || OffsetError::Vertex {
            vertex: v,
            faces: faces.clone(),
        };
        if let Some(x) = on_tangent_edge(solid, v, &edges_at[v], &faces, along, surfaces) {
            out.push(x);
            continue;
        }
        // A pole of a face (cone apex, sphere pole) moves to the pole of
        // its offset surface.
        let mut start = None;
        for &f in &faces {
            let old = &solid.faces[f].surface;
            if let Some(pole) = old.pole_at(p, 10.0 * tol::LINEAR) {
                start = surfaces[f]
                    .poles()
                    .into_iter()
                    .find(|q| q.side == pole.side)
                    .map(|q| q.point);
            }
        }
        if start.is_none() {
            if let Some(x) = on_seam(solid, p, &edges_at[v], &faces, surfaces) {
                out.push(x);
                continue;
            }
        }
        let mut x = match start {
            Some(x) => x,
            None => {
                let rows: Vec<(DVec3, f64)> = faces
                    .iter()
                    .map(|&f| {
                        let s = &solid.faces[f].surface;
                        (s.normal(s.project(p)), along[f])
                    })
                    .collect();
                p + solve_rows(&rows)
            }
        };
        let residual = |x: DVec3| {
            faces
                .iter()
                .map(|&f| signed_distance(&surfaces[f], x).abs())
                .fold(0.0, f64::max)
        };
        // Faces that do not meet exactly have no common point to go to.
        if close > CLOSE && start.is_none() {
            let rows: Vec<(DVec3, f64)> = (faces.iter())
                .map(|&f| {
                    let s = &solid.faces[f].surface;
                    (s.normal(s.project(p)), along[f])
                })
                .collect();
            let new: Vec<&Surface> = faces.iter().map(|&f| &surfaces[f]).collect();
            let x = gapped::between(&new, p + gapped::damped(&rows));
            if !x.is_finite() || residual(x) > close {
                return Err(fail());
            }
            out.push(x);
            continue;
        }
        for _ in 0..40 {
            if residual(x) <= 1e-3 * tol::LINEAR {
                break;
            }
            let rows: Vec<(DVec3, f64)> = faces
                .iter()
                .map(|&f| {
                    let s = &surfaces[f];
                    (s.normal(s.project(x)), signed_distance(s, x))
                })
                .collect();
            let step = solve_rows(&rows);
            if !step.is_finite() {
                return Err(fail());
            }
            x -= step;
        }
        if !x.is_finite() || residual(x) > close {
            return Err(fail());
        }
        out.push(x);
    }
    Ok(out)
}

/// The new place of a vertex at `p` that ends a seam edge: the offset seam is
/// the same iso-curve of the offset surface (an analytic offset keeps its
/// frame, a fitted one its parameters), so the vertex is the point on that
/// iso-curve that meets the other faces (a one-dimensional Newton from the old
/// parameter). Where the offset faces meet nearest the linear prediction is
/// another place: it drifts around the face when a neighbour's normal leans
/// across the seam (a hole drilled at an angle to its floor). `None` when no
/// edge at the vertex is a seam with another face to meet, or the solve does
/// not land on every face.
fn on_seam(
    solid: &Solid,
    p: DVec3,
    edges: &[EdgeId],
    faces: &[FaceId],
    surfaces: &[Surface],
) -> Option<DVec3> {
    let residual = |x: DVec3| {
        faces
            .iter()
            .map(|&f| signed_distance(&surfaces[f], x).abs())
            .fold(0.0, f64::max)
    };
    for &e in edges {
        let edge = &solid.edges[e];
        if !edge.seam {
            continue;
        }
        let f = solid.edge_faces(e)[0];
        let Some(&g) = faces.iter().find(|&&h| h != f) else {
            continue;
        };
        let old = &solid.faces[f].surface;
        let dom = old.domain();
        // The direction the seam is constant in: a periodic one along
        // which both its ends and its middle have one parameter.
        let at = |t: f64| old.project(edge.eval(t));
        let uvs = [at(edge.t0), at(0.5 * (edge.t0 + edge.t1)), at(edge.t1)];
        let Some(dir) = [(0, dom.u_period), (1, dom.v_period)]
            .into_iter()
            .filter_map(|(d, period)| period.map(|w| (d, w)))
            .find(|&(d, w)| {
                uvs.iter().all(|uv| {
                    let diff = uv[d] - uvs[0][d];
                    (diff - w * (diff / w).round()).abs() <= 1e-7 * w
                })
            })
            .map(|(d, _)| d)
        else {
            continue;
        };
        let seam = old.project(p);
        let new = &surfaces[f];
        let point = |s: f64| {
            let mut uv = seam;
            uv[1 - dir] = s;
            new.eval(uv)
        };
        let gap = |s: f64| signed_distance(&surfaces[g], point(s));
        let mut s = seam[1 - dir];
        let h = 1e-7 * s.abs().max(1.0);
        let mut solved = false;
        for _ in 0..40 {
            let d = gap(s);
            if !d.is_finite() {
                break;
            }
            if d.abs() <= 1e-3 * tol::LINEAR {
                solved = true;
                break;
            }
            let slope = (gap(s + h) - gap(s - h)) / (2.0 * h);
            if !slope.is_finite() || slope.abs() < 1e-12 {
                break;
            }
            s -= d / slope;
        }
        let x = point(s);
        if solved && x.is_finite() && residual(x) <= CLOSE {
            return Some(x);
        }
    }
    None
}

/// The new place of vertex `v` when it ends an edge along which two faces
/// are tangent (a plane running into a round): the offset faces touch
/// there instead of crossing, so Newton on their distances finds the
/// vertex only up to a drift across the touching line (the distance grows
/// with the square of the drift). The offset edge is known exactly, the
/// old edge moved along the faces' common normal; the vertex is the point
/// on it that meets a face crossing it (a one-dimensional Newton from the
/// old end), or its old end moved when no face does. `None` when no edge at
/// `v` is such an edge or the solve does not land on every face.
fn on_tangent_edge(
    solid: &Solid,
    v: VertexId,
    edges: &[EdgeId],
    faces: &[FaceId],
    along: &[f64],
    surfaces: &[Surface],
) -> Option<DVec3> {
    let residual = |x: DVec3| {
        faces
            .iter()
            .map(|&f| signed_distance(&surfaces[f], x).abs())
            .fold(0.0, f64::max)
    };
    for &e in edges {
        let edge = &solid.edges[e];
        let fs = solid.edge_faces(e);
        if edge.seam || fs.len() != 2 || fs[0] == fs[1] {
            continue;
        }
        let [fa, fb] = [fs[0], fs[1]];
        let (oa, ob) = (&solid.faces[fa].surface, &solid.faces[fb].surface);
        let moved = |p: DVec3| -> Option<DVec3> {
            let (na, nb) = (oa.normal(oa.project(p)), ob.normal(ob.project(p)));
            let (da, db) = (na * along[fa], nb * along[fb]);
            (na.cross(nb).length() <= 1e-6 && da.distance(db) <= tol::LINEAR)
                .then_some(p + 0.5 * (da + db))
        };
        if moved(edge.curve.eval(0.5 * (edge.t0 + edge.t1))).is_none() {
            continue;
        }
        // Past its ends (a wall leaning over an opening) the edge runs
        // straight on along the face, which extends there.
        let at = |t: f64| {
            let end = t.clamp(edge.t0, edge.t1);
            let p = edge.curve.eval(end);
            if t == end {
                return moved(p);
            }
            let on = oa.project(p + edge.curve.d1(end) * (t - end));
            moved(oa.eval(on))
        };
        let t_end = if edge.start == v { edge.t0 } else { edge.t1 };
        let Some(mut x) = at(t_end) else {
            continue;
        };
        // Only a face that crosses the edge says where on it the vertex is.
        // One tangent to the two (four faces of a rounded rim meeting at its
        // corner) says nothing: the moved end is the vertex.
        let p = edge.curve.eval(t_end);
        let normal = oa.normal(oa.project(p));
        let crosses = |f: FaceId| {
            let s = &solid.faces[f].surface;
            s.normal(s.project(p)).cross(normal).length() > 1e-6
        };
        let other = faces.iter().find(|&&f| f != fa && f != fb && crosses(f));
        if let Some(&g) = other {
            let gap = |t: f64| at(t).map(|x| signed_distance(&surfaces[g], x));
            let h = 1e-7 * (edge.t1 - edge.t0).abs().max(1.0);
            let mut t = t_end;
            let mut solved = false;
            for _ in 0..40 {
                let Some(d) = gap(t) else {
                    break;
                };
                if d.abs() <= 1e-3 * tol::LINEAR {
                    solved = true;
                    break;
                }
                let (Some(up), Some(down)) = (gap(t + h), gap(t - h)) else {
                    break;
                };
                let slope = (up - down) / (2.0 * h);
                if !slope.is_finite() || slope.abs() < 1e-12 {
                    break;
                }
                t -= d / slope;
            }
            match at(t) {
                Some(q) if solved => x = q,
                _ => continue,
            }
        }
        if x.is_finite() && residual(x) <= CLOSE {
            return Some(x);
        }
    }
    None
}

// ---- edges --------------------------------------------------------------------

/// `c` run backwards (`t ↦ −t` for lines, circles and ellipses, `t ↦ a + b −
/// t` for splines).
pub(crate) fn reversed(c: &Curve) -> Curve {
    match c {
        Curve::Line(l) => Curve::Line(Line {
            origin: l.origin,
            dir: -l.dir,
        }),
        Curve::Circle(k) => Curve::Circle(Circle { y: -k.y, ..*k }),
        Curve::Ellipse(e) => Curve::Ellipse(Ellipse { y: -e.y, ..*e }),
        Curve::Intersection(m) => Curve::Intersection(Arc::new(m.reversed())),
        Curve::Bspline(b) => Curve::Bspline(Arc::new(b.reversed())),
        Curve::Spline(s) => Curve::Spline(s.reversed()),
    }
}

/// The iso-curve candidate of an offset edge: when the old edge runs along
/// an iso-curve of a free-form face (a B-spline or swept surface), the
/// fitted offset of that face, which keeps its parameters, has the offset
/// edge along the same iso-curve. Tangent edges between free-form faces and
/// seams need it: there the offset faces touch instead of crossing, and
/// intersecting them is ill-conditioned.
pub(crate) fn iso_candidate(old: &Surface, new: &Surface, edge: &Edge) -> Option<Curve> {
    let nb = match new {
        Surface::Bspline(b) => b.clone(),
        // The offset of a sweep about an axis is such a sweep.
        Surface::Sweep(s) => s.to_bspline()?,
        _ => return None,
    };
    if !matches!(old, Surface::Bspline(_) | Surface::Sweep(_)) {
        return None;
    }
    let uvs: Vec<DVec2> = (0..=6)
        .map(|k| old.project(edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / 6.0)))
        .collect();
    let dom = nb.domain();
    for dir in 0..2 {
        let width = dom[dir][1] - dom[dir][0];
        let t0 = uvs[0][dir];
        let constant = uvs.iter().all(|uv| {
            let mut diff = uv[dir] - t0;
            if nb.periodic()[dir] {
                diff -= width * (diff / width).round();
            }
            diff.abs() <= 1e-7 * width
        });
        if constant {
            return nb.iso(dir, t0).ok().map(|c| Curve::Bspline(Arc::new(c)));
        }
    }
    None
}

/// The parameter range of `curve` from `a` to `b` (both on it), running in
/// the direction of the curve; `closed` for an edge that starts and ends at
/// one vertex (a whole period).
pub(crate) fn range_on(curve: &Curve, a: DVec3, b: DVec3, closed: bool) -> Option<[f64; 2]> {
    let t0 = curve.project(a);
    match curve.period() {
        Some(period) if closed => Some([t0, t0 + period]),
        Some(period) => {
            let t1 = t0 + (curve.project(b) - t0).rem_euclid(period);
            (t1 > t0).then_some([t0, t1])
        }
        None if closed => None,
        None => {
            let t1 = curve.project(b);
            (t1 > t0).then_some([t0, t1])
        }
    }
}

/// The candidate curve of an offset edge: the old curve's kind through the
/// new vertices (a line parallel to the old one, a circle coaxial with the
/// old one), or `None`.
pub(crate) fn mapped(old: &Curve, start: DVec3) -> Option<Curve> {
    match old {
        Curve::Line(l) => Some(Curve::Line(Line {
            origin: start,
            dir: l.dir,
        })),
        Curve::Circle(c) => {
            let n = c.normal();
            let center = c.center + n * (start - c.center).dot(n);
            let radius = (start - center).length();
            (radius > 10.0 * tol::LINEAR).then_some(Curve::Circle(Circle {
                center,
                radius,
                ..*c
            }))
        }
        _ => None,
    }
}

/// Does `curve` over `range` run through `a` and `b` and lie on both
/// surfaces?
pub(crate) fn fits(
    curve: &Curve,
    range: [f64; 2],
    a: DVec3,
    b: DVec3,
    sa: &Surface,
    sb: &Surface,
) -> bool {
    if curve.eval(range[0]).distance(a) > CLOSE || curve.eval(range[1]).distance(b) > CLOSE {
        return false;
    }
    (0..=8).all(|k| {
        let p = curve.eval(range[0] + (range[1] - range[0]) * k as f64 / 8.0);
        signed_distance(sa, p).abs() <= CLOSE && signed_distance(sb, p).abs() <= CLOSE
    })
}

/// [`fits`] for an edge that may lie `close` off: with a gap it is measured
/// all along.
fn fits_within(
    close: f64,
    curve: &Curve,
    range: [f64; 2],
    [a, b]: [DVec3; 2],
    [sa, sb]: [&Surface; 2],
) -> bool {
    if close > CLOSE {
        gapped::off(curve, range, [a, b], [sa, sb]) <= close
    } else {
        fits(curve, range, a, b, sa, sb)
    }
}

/// The new curve and range of edge `e`.
fn offset_edge(
    solid: &Solid,
    e: EdgeId,
    surfaces: &[Surface],
    along: &[f64],
    vertices: &[DVec3],
    close: f64,
) -> Result<(Curve, f64, f64), OffsetError> {
    let edge = &solid.edges[e];
    let faces = solid.edge_faces(e);
    let [fa, fb] = [faces[0], faces[faces.len() - 1]];
    let (sa, sb) = (&surfaces[fa], &surfaces[fb]);
    let (a, b) = (vertices[edge.start], vertices[edge.end]);
    let closed = edge.is_closed();
    let fail = |what| OffsetError::Edge {
        edge: e,
        faces: [fa, fb],
        what,
    };
    // The old edge's direction at its start, and its span (periodic arcs).
    let old_dir = edge.curve.d1(edge.t0).normalize_or_zero();
    let old_span = edge.t1 - edge.t0;
    let turned = |curve: &Curve, range: [f64; 2]| -> bool {
        let new_dir = curve.d1(range[0]).normalize_or_zero();
        if new_dir.dot(old_dir) < 0.0 {
            return true;
        }
        // An arc whose ends crossed: its span jumps by about a turn.
        matches!(curve, Curve::Circle(_) | Curve::Ellipse(_))
            && matches!(edge.curve, Curve::Circle(_) | Curve::Ellipse(_))
            && !closed
            && (range[1] - range[0] - old_span).abs() > 0.5 * PI
    };
    if let Some(curve) = mapped(&edge.curve, a) {
        if let Some(range) = range_on(&curve, a, b, closed) {
            if fits_within(close, &curve, range, [a, b], [sa, sb]) {
                if turned(&curve, range) {
                    return Err(OffsetError::DoesNotFit {
                        faces: vec![fa, fb],
                    });
                }
                return Ok((curve, range[0], range[1]));
            }
        }
        // A line whose ends swapped: the edge would run backwards (a wall
        // thinner than the distance).
        if let Curve::Line(l) = &curve {
            if !closed && (b - a).dot(l.dir) <= tol::LINEAR {
                let rest = Line { dir: -l.dir, ..*l };
                let flipped = Curve::Line(rest);
                if fits_within(close, &flipped, [0.0, (b - a).length()], [a, b], [sa, sb]) {
                    return Err(OffsetError::DoesNotFit {
                        faces: vec![fa, fb],
                    });
                }
            }
        }
    }
    // An iso-curve of a free-form face, turned to run like the old edge.
    for f in [fa, fb] {
        let Some(curve) = iso_candidate(&solid.faces[f].surface, &surfaces[f], edge) else {
            continue;
        };
        let curve = if curve.d1(curve.project(a)).dot(old_dir) < 0.0 {
            reversed(&curve)
        } else {
            curve
        };
        if let Some(range) = range_on(&curve, a, b, closed) {
            if fits_within(close, &curve, range, [a, b], [sa, sb]) {
                if turned(&curve, range) {
                    return Err(OffsetError::DoesNotFit {
                        faces: vec![fa, fb],
                    });
                }
                return Ok((curve, range[0], range[1]));
            }
        }
    }
    if fa == fb || edge.seam {
        return Err(fail("the offset seam is not an iso-curve of the face"));
    }
    // Faces that do not meet exactly have no line in common to look for.
    if close > CLOSE {
        let old = [fa, fb].map(|f| &solid.faces[f].surface);
        let by = [along[fa], along[fb]];
        let (curve, range) = gapped::laid_between(edge, old, [sa, sb], by, [a, b], close)
            .ok_or_else(|| fail("the offset faces lie too far apart along the edge"))?;
        if turned(&curve, range) {
            return Err(OffsetError::DoesNotFit {
                faces: vec![fa, fb],
            });
        }
        return Ok((curve, range[0], range[1]));
    }
    // The general case: intersect the offset surfaces near the edge.
    let mut lo = a.min(b);
    let mut hi = a.max(b);
    let reach = along[fa].abs().max(along[fb].abs());
    for k in 0..=8 {
        let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / 8.0);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let margin = 2.0 * reach + 0.1 * (hi - lo).length() + 1.0;
    let region = Aabb::new(lo - DVec3::splat(margin), hi + DVec3::splat(margin));
    let ssi = surface_surface(sa, sb, &region).map_err(|_| fail("the offset faces do not meet"))?;
    let predicted = {
        let p = edge.eval(0.5 * (edge.t0 + edge.t1));
        let rows: Vec<(DVec3, f64)> = [fa, fb]
            .iter()
            .map(|&f| {
                let s = &solid.faces[f].surface;
                (s.normal(s.project(p)), along[f])
            })
            .collect();
        p + solve_rows(&rows)
    };
    let mut best: Option<(f64, Curve, [f64; 2])> = None;
    for branch in ssi.curves() {
        let curve = match &branch.geom {
            IsectGeom::Exact { curve, .. } => curve.clone(),
            IsectGeom::Marched(m) => Curve::Intersection(Arc::new((**m).clone())),
        };
        if curve.distance(a) > tol::LINEAR || curve.distance(b) > tol::LINEAR {
            continue;
        }
        let t = curve.project(a);
        let curve = if curve.d1(t).dot(old_dir) < 0.0 {
            reversed(&curve)
        } else {
            curve
        };
        let Some(range) = range_on(&curve, a, b, closed) else {
            continue;
        };
        if !fits(&curve, range, a, b, sa, sb) {
            continue;
        }
        let mid = curve.eval(0.5 * (range[0] + range[1]));
        let score = mid.distance(predicted);
        if best.as_ref().is_none_or(|(s, ..)| score < *s) {
            best = Some((score, curve, range));
        }
    }
    let (_, curve, range) =
        best.ok_or_else(|| fail("the offset faces do not meet along the edge"))?;
    if turned(&curve, range) {
        return Err(OffsetError::DoesNotFit {
            faces: vec![fa, fb],
        });
    }
    Ok((curve, range[0], range[1]))
}
