// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fill with a continuity per boundary curve (docs/design/gsd-depth.md §2).
//!
//! A boundary with corners is filled as a polygon ([`super::fill_polygon`]):
//! one face for four corners, else one per corner meeting in the middle. A
//! smooth one is filled as a disc ([`super::fill_disc`]): a middle face and
//! four round it, so no face has a corner on the smooth boundary, where its
//! tangent plane would be lost. The faces are pieces of one smooth map, so
//! they continue each other. With one or two corners the fill is the one
//! patch of [`super::fill_with`].
//!
//! What was reached is read off the finished faces, per boundary curve.

use super::fill_disc::Disc;
use super::fill_polygon::Polygon;
use super::fill_rim::{Rim, CORNER};
use super::fitted::{nodes, onto};
use super::options::{node_grid, FIT_TOLERANCE, TENSIONS};
use super::{fill_with, grid_sheet, Chain, FillOptions, SurfError};
use crate::brep::Solid;
use crate::bspline::{BsplineCurve, BsplineSurface, PatchSide};
use crate::gsd_ops::{normal_curvature, support_normal, Continuity};
use crate::sew::{join, JoinOptions, MERGE_DISTANCE};
use crate::surface::Surface;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// Intervals each way of a patch to start with, and the most tried.
const FIRST: usize = 16;
const MOST: usize = 128;

/// The middle face of a disc reaches this far.
const INNER: f64 = 0.5;

/// Readings along a boundary curve.
const READINGS: usize = 33;

/// Samples per edge of a support's face.
const EDGE_SAMPLES: usize = 16;

/// How far a cut of a smooth boundary moves to meet a joint, in turns.
const TO_JOINT: f64 = 0.06;

/// A place on an edge of a support's face.
#[derive(Clone, Copy, Debug)]
pub struct FaceEdge {
    pub at: DVec3,
    /// The unit tangent of the edge.
    pub t: DVec3,
    /// The unit direction from the edge into the face.
    pub into: DVec3,
}

/// A face a boundary curve lies on.
#[derive(Clone, Debug)]
pub struct SupportFace {
    pub surface: Surface,
    /// Its edges: the fill goes on away from the face. None for a plane.
    pub edges: Vec<FaceEdge>,
}

impl SupportFace {
    /// Face `f` of `solid`.
    pub fn of(solid: &Solid, f: usize) -> SupportFace {
        let face = &solid.faces[f];
        let edges = face
            .loops
            .iter()
            .flatten()
            .flat_map(|ce| {
                let e = &solid.edges[ce.edge];
                let way = if ce.reversed { -1.0 } else { 1.0 };
                (0..EDGE_SAMPLES).map(move |k| {
                    let x = e.t0 + (e.t1 - e.t0) * (k as f64 + 0.5) / EDGE_SAMPLES as f64;
                    let at = e.eval(x);
                    let t = (e.curve.d1(x) * way * (e.t1 - e.t0).signum()).normalize_or_zero();
                    let n = face.normal(face.surface.project(at));
                    FaceEdge {
                        at,
                        t,
                        into: n.cross(t).normalize_or_zero(),
                    }
                })
            })
            .collect();
        SupportFace {
            surface: face.surface.clone(),
            edges,
        }
    }

    pub fn plane(plane: crate::geom::Plane) -> SupportFace {
        SupportFace {
            surface: Surface::Plane(plane),
            edges: Vec::new(),
        }
    }
}

/// What one boundary curve asks for.
#[derive(Clone, Debug, Default)]
pub struct FillSide {
    pub continuity: Continuity,
    /// The faces of its support; none: position only.
    pub faces: Vec<SupportFace>,
}

/// How a finished fill meets one boundary curve: the worst along it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SideReading {
    pub distance: f64,
    /// Radians between the tangent planes of the fill and the support (0
    /// without one).
    pub angle: f64,
    /// The difference of the curvatures across the curve, 1/mm.
    pub curvature: f64,
}

/// A fill and what it reached, per boundary curve.
#[derive(Clone, Debug)]
pub struct Filled {
    pub sheet: Solid,
    pub sides: Vec<SideReading>,
}

/// One patch of the fill: its map from the unit square and which of its
/// sides lie on the boundary.
struct Quad<'a> {
    at: Box<dyn Fn(f64, f64) -> DVec3 + 'a>,
    rims: Vec<PatchSide>,
}

/// The two kinds of domain.
enum Domain<'a> {
    Disc(Disc<'a>, [f64; 4]),
    Polygon(Polygon, usize),
}

/// [`fill_through`] at most one point.
pub fn fill_sides(
    boundary: &Chain,
    sides: &[FillSide],
    passing: Option<DVec3>,
    one_face: bool,
) -> Result<Filled, SurfError> {
    fill_through(boundary, sides, passing.as_slice(), one_face)
}

/// The fill of `boundary`, `sides` one per curve of the chain in its order,
/// through the points `passing`; as the one patch of [`fill_with`] whatever
/// the boundary when `one_face`. That patch, which a boundary with one or two
/// corners gets too, takes one point at most.
pub fn fill_through(
    boundary: &Chain,
    sides: &[FillSide],
    passing: &[DVec3],
    one_face: bool,
) -> Result<Filled, SurfError> {
    fill_pulled(boundary, sides, &[], passing, one_face)
}

/// [`fill_through`] with a tension per boundary curve: how long the fill
/// keeps to that curve's support, 1 as by itself. The one patch has none.
pub fn fill_pulled(
    boundary: &Chain,
    sides: &[FillSide],
    tensions: &[f64],
    passing: &[DVec3],
    one_face: bool,
) -> Result<Filled, SurfError> {
    if tensions
        .iter()
        .any(|t| !(TENSIONS[0]..=TENSIONS[1]).contains(t))
    {
        return Err(SurfError::Tension);
    }
    let rim = Rim::new(boundary, sides)?.pulled(tensions);
    let n = boundary.curves.len();
    let free = (0..n).all(|k| rim.continuity(k) == Continuity::Point);
    let corners: Vec<usize> = (0..n).filter(|&k| rim.corner(k) > CORNER).collect();
    let few = matches!(corners.len(), 1 | 2);
    if (free && passing.len() < 2) || one_face || few {
        if rim.is_pulled() && !free {
            return Err(SurfError::FillTension);
        }
        if passing.len() > 1 {
            return Err(SurfError::FillCorners);
        }
        if (0..n).any(|k| rim.continuity(k) == Continuity::Curvature) {
            return Err(SurfError::FillCorners);
        }
        let sheet = one_patch(boundary, sides, passing.first().copied())?;
        let sides = readings(&sheet, &rim);
        return Ok(Filled { sheet, sides });
    }
    let domain = if corners.is_empty() {
        Domain::Disc(Disc::new(&rim)?, cuts(&rim))
    } else {
        Domain::Polygon(Polygon::new(&rim, &corners)?, corners.len())
    };
    let mut sheet = domain.sheet(boundary, None)?;
    if !passing.is_empty() {
        let mut pushes = Pushes::new(passing.iter().map(|&p| domain.nearest(p)).collect());
        // The fit passes its nodes only: what is left is pushed once more.
        for round in 0..4 {
            let left = (passing.iter().zip(&pushes.at))
                .map(|(&p, &x)| match round {
                    0 => Some(p - domain.at(x)),
                    _ => Some(p - closest(&sheet, p)?),
                })
                .collect::<Option<Vec<_>>>()
                .ok_or(SurfError::Degenerate)?;
            if round > 0 && left.iter().all(|l| l.length() <= 1e-7) {
                break;
            }
            pushes.push(&domain, &left).ok_or(SurfError::Degenerate)?;
            sheet = domain.sheet(boundary, Some(&pushes))?;
        }
    }
    let sides = readings(&sheet, &rim);
    Ok(Filled { sheet, sides })
}

/// The one patch of [`fill_with`]: its continuity fades at the corners.
fn one_patch(
    boundary: &Chain,
    sides: &[FillSide],
    passing: Option<DVec3>,
) -> Result<Solid, SurfError> {
    let mut opts = FillOptions {
        passing,
        ..FillOptions::default()
    };
    for f in sides
        .iter()
        .filter(|s| s.continuity != Continuity::Point)
        .flat_map(|s| &s.faces)
    {
        opts.supports.push(f.surface.clone());
        opts.support_points
            .push(f.edges.iter().map(|e| e.at).collect());
    }
    fill_with(boundary, &opts)
}

/// The point of `sheet` nearest `p`.
fn closest(sheet: &Solid, p: DVec3) -> Option<DVec3> {
    let (_, _, f, uv) = support_normal(sheet, p)?;
    Some(sheet.faces[f].surface.eval(uv))
}

/// Four places round a smooth boundary to cut it at, in turns: quarters,
/// moved to a joint of its curves when there is one near.
fn cuts(rim: &Rim<'_>) -> [f64; 4] {
    let length = rim.arc.length();
    let joints: Vec<f64> = std::iter::once(0.0)
        .chain(rim.arc.joints())
        .map(|j| j / length)
        .collect();
    [0.0, 0.25, 0.5, 0.75].map(|x: f64| {
        joints
            .iter()
            .copied()
            .filter(|j| (j - x).abs() <= TO_JOINT)
            .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
            .unwrap_or(x)
    })
}

/// How a fill is moved to go through points: at each of them a bump that
/// vanishes at the boundary to the order the continuity asks for. Several
/// bumps are narrower and are set together, so that each point is met with
/// all of them at work.
struct Pushes {
    /// The places in the domain.
    at: Vec<DVec2>,
    /// The height of the bump of each.
    by: Vec<DVec3>,
}

/// The width of one bump among several, in the domain (of radius 1).
const BUMP: f64 = 0.5;

impl Pushes {
    fn new(at: Vec<DVec2>) -> Pushes {
        let by = vec![DVec3::ZERO; at.len()];
        Pushes { at, by }
    }

    /// The share of the bump at place `k` felt at `x`.
    fn share(&self, k: usize, x: DVec2) -> f64 {
        match self.at.len() {
            1 => 1.0,
            _ => (1.0 + (x - self.at[k]).length_squared() / (BUMP * BUMP)).powf(-0.5),
        }
    }

    fn by(&self, domain: &Domain, x: DVec2) -> DVec3 {
        let sum: DVec3 = (self.by.iter().enumerate())
            .map(|(k, &by)| by * self.share(k, x))
            .sum();
        sum * domain.bump(x)
    }

    /// Adds what moves every place by its `more`; `None` when two places are
    /// the same.
    fn push(&mut self, domain: &Domain, more: &[DVec3]) -> Option<()> {
        // Elimination by columns: the shares make a positive definite matrix.
        let n = self.at.len();
        let mut rows: Vec<Vec<f64>> = (self.at.iter())
            .map(|&x| (0..n).map(|k| self.share(k, x)).collect())
            .collect();
        let mut right: Vec<DVec3> = (more.iter().zip(&self.at))
            .map(|(&m, &x)| m / domain.bump(x))
            .collect();
        for i in 0..n {
            if !(rows[i][i] > 1e-9) {
                return None;
            }
            let (done, rest) = rows.split_at_mut(i + 1);
            let pivot = &done[i];
            for (j, row) in rest.iter_mut().enumerate() {
                let f = row[i] / pivot[i];
                for (x, p) in row.iter_mut().zip(pivot).skip(i) {
                    *x -= f * p;
                }
                let taken = right[i] * f;
                right[i + 1 + j] -= taken;
            }
        }
        for i in (0..n).rev() {
            let known: DVec3 = (i + 1..n).map(|k| right[k] * rows[i][k]).sum();
            right[i] = (right[i] - known) / rows[i][i];
        }
        for (by, more) in self.by.iter_mut().zip(right) {
            *by += more;
        }
        Some(())
    }
}

pub(super) fn bilinear(q: [DVec2; 4], u: f64, v: f64) -> DVec2 {
    q[0].lerp(q[1], u).lerp(q[3].lerp(q[2], u), v)
}

impl Domain<'_> {
    fn at(&self, x: DVec2) -> DVec3 {
        match self {
            Domain::Disc(d, _) => d.at_point(x),
            Domain::Polygon(p, _) => p.at(x),
        }
    }

    fn bump(&self, x: DVec2) -> f64 {
        match self {
            Domain::Disc(..) => Disc::bump(x),
            Domain::Polygon(p, _) => p.bump(x),
        }
    }

    /// Where the fill comes nearest `p`, not too near the boundary.
    fn nearest(&self, p: DVec3) -> DVec2 {
        let top = self.bump(DVec2::ZERO);
        let mut best = (f64::INFINITY, DVec2::ZERO);
        let mut look = |from: DVec2, step: f64| {
            for i in -12i32..=12 {
                for j in -12i32..=12 {
                    let x = from + DVec2::new(f64::from(i), f64::from(j)) * step;
                    let inside = match self {
                        Domain::Disc(..) => x.length() < 0.95,
                        Domain::Polygon(q, n) => {
                            // Inside, by the largest outward distance.
                            let half = q.vertex(0).length();
                            x.length() < half && self.bump(x) > 0.0 && {
                                (0..*n).all(|k| {
                                    let m = 0.5 * (q.vertex(k) + q.vertex(k + 1));
                                    x.dot(m) < 1.0
                                })
                            }
                        }
                    };
                    if !inside || self.bump(x) < 0.02 * top {
                        continue;
                    }
                    let d = self.at(x).distance(p);
                    if d < best.0 {
                        best = (d, x);
                    }
                }
            }
            best.1
        };
        let first = look(DVec2::ZERO, 0.1);
        look(first, 0.01)
    }

    fn quads<'b>(
        &'b self,
        map: &'b dyn Fn(DVec2) -> DVec3,
        polar: &'b dyn Fn(f64, f64) -> DVec3,
    ) -> Vec<Quad<'b>> {
        let side = |dir: usize, end: bool| PatchSide { dir, end };
        match self {
            Domain::Disc(_, cuts) => {
                let c = cuts.map(|x| DVec2::from_angle(TAU * x) * INNER);
                let mut out = vec![Quad {
                    at: Box::new(move |u, v| map(bilinear(c, u, v))),
                    rims: Vec::new(),
                }];
                for k in 0..4 {
                    let (a, b) = (c[k], c[(k + 1) % 4]);
                    out.push(Quad {
                        at: Box::new(move |u, v| {
                            // Along one ray from the middle face outwards.
                            let q = a.lerp(b, v);
                            polar(q.length() + (1.0 - q.length()) * u, q.y.atan2(q.x))
                        }),
                        rims: vec![side(0, true)],
                    });
                }
                out
            }
            Domain::Polygon(p, 4) => {
                let c = [0, 1, 2, 3].map(|k| p.vertex(k));
                vec![Quad {
                    at: Box::new(move |u, v| map(bilinear(c, u, v))),
                    rims: vec![side(0, false), side(0, true), side(1, false), side(1, true)],
                }]
            }
            Domain::Polygon(p, n) => (0..*n)
                .map(|k| {
                    let mid = |k: usize| 0.5 * (p.vertex(k) + p.vertex(k + 1));
                    let c = [p.vertex(k), mid(k), DVec2::ZERO, mid(k + n - 1)];
                    Quad {
                        at: Box::new(move |u, v| map(bilinear(c, u, v))),
                        rims: vec![side(0, false), side(1, false)],
                    }
                })
                .collect(),
        }
    }

    /// The faces, moved by `pushes`.
    fn sheet(&self, boundary: &Chain, pushes: Option<&Pushes>) -> Result<Solid, SurfError> {
        let moved = |x: DVec2| pushes.map_or(DVec3::ZERO, |p| p.by(self, x));
        let map = |x: DVec2| self.at(x) + moved(x);
        let polar = |r: f64, theta: f64| match self {
            Domain::Disc(d, _) => d.at(r, theta) + moved(DVec2::from_angle(theta) * r),
            Domain::Polygon(..) => map(DVec2::from_angle(theta) * r),
        };
        let quads = self.quads(&map, &polar);
        let mut n = FIRST;
        // All patches on the same nodes, so neighbours share their sides.
        let patches = loop {
            let at = nodes(&[0.0, 1.0], n);
            let patches = quads
                .iter()
                .map(|q| node_grid(&q.at, &at, &at))
                .collect::<Result<Vec<_>, _>>()?;
            if patches
                .iter()
                .any(|p| p.points().iter().any(|q| !q.is_finite()))
            {
                return Err(SurfError::Degenerate);
            }
            let mut left: f64 = 0.0;
            for (p, q) in patches.iter().zip(&quads) {
                for a in at.windows(2) {
                    for b in at.windows(2).step_by(n / FIRST) {
                        let (u, v) = (0.5 * (a[0] + a[1]), 0.5 * (b[0] + b[1]));
                        left = left
                            .max(p.eval(DVec2::new(u, v)).distance((q.at)(u, v)))
                            .max(p.eval(DVec2::new(v, u)).distance((q.at)(v, u)));
                    }
                }
            }
            if left <= FIT_TOLERANCE || n >= MOST {
                // Only the boundary is prescribed; inside the fit is the
                // fill, as long as it stays by the map.
                if left > 10.0 * MERGE_DISTANCE {
                    return Err(SurfError::NotFitted { deviation: left });
                }
                break patches;
            }
            n *= 2;
        };
        let mut parts = Vec::with_capacity(patches.len());
        for (p, q) in patches.iter().zip(&quads) {
            let p = on_boundary(p, &q.rims, &boundary.curves)?;
            if folded(&p) {
                return Err(SurfError::Degenerate);
            }
            parts.push(grid_sheet(&[vec![p]], false, false)?);
        }
        if parts.len() == 1 {
            return parts.pop().ok_or(SurfError::Degenerate);
        }
        let refs: Vec<&Solid> = parts.iter().collect();
        join(&refs, &JoinOptions::default())
            .map(|j| j.body)
            .map_err(|_| SurfError::Degenerate)
    }
}

/// `p` with its sides `rims` exactly on the boundary.
fn on_boundary(
    p: &BsplineSurface,
    rims: &[PatchSide],
    boundary: &[BsplineCurve],
) -> Result<BsplineSurface, SurfError> {
    let mut p = p.clone();
    let [[ua, ub], [va, vb]] = p.domain();
    for a in [false, true] {
        for b in [false, true] {
            let touches = rims
                .iter()
                .any(|r| (r.dir == 0 && r.end == a) || (r.dir == 1 && r.end == b));
            if !touches {
                continue;
            }
            let at = p.eval(DVec2::new(if a { ub } else { ua }, if b { vb } else { va }));
            let to = boundary
                .iter()
                .map(|c| c.closest(at).1)
                .min_by(|x, y| x.distance(at).total_cmp(&y.distance(at)))
                .unwrap_or(at);
            p = p.with_corner([a, b], to).ok_or(SurfError::Degenerate)?;
        }
    }
    for r in rims {
        p = onto(&p, *r, boundary);
    }
    Ok(p)
}

/// Does the patch turn over itself (neighbouring normals more than a right
/// angle apart)?
pub(super) fn folded(p: &BsplineSurface) -> bool {
    const N: usize = 24;
    let [[ua, ub], [va, vb]] = p.domain();
    let normal = |i: usize, j: usize| {
        let at = |a: f64, b: f64, k: usize| a + (b - a) * (k as f64 + 0.5) / N as f64;
        p.normal(DVec2::new(at(ua, ub, i), at(va, vb, j)))
    };
    (0..N).any(|i| {
        (0..N).any(|j| {
            let n = normal(i, j);
            (i + 1 < N && n.dot(normal(i + 1, j)) < 0.0)
                || (j + 1 < N && n.dot(normal(i, j + 1)) < 0.0)
        })
    })
}

/// How `sheet` meets every curve of the boundary.
pub(super) fn readings(sheet: &Solid, rim: &Rim<'_>) -> Vec<SideReading> {
    (0..rim.sides.len())
        .map(|k| {
            let [a, b] = rim.arc.curves[k].domain();
            let mut out = SideReading::default();
            for i in 0..READINGS {
                let x = a + (b - a) * (i as f64 + 0.5) / READINGS as f64;
                let spot = rim.spot_on(k, x);
                let Some((n, d, f, uv)) = support_normal(sheet, spot.at) else {
                    continue;
                };
                out.distance = out.distance.max(d);
                let Some(held) = rim.held(&spot, DVec3::ZERO) else {
                    continue;
                };
                let same = if n.dot(held.n) < 0.0 { -1.0 } else { 1.0 };
                out.angle = out.angle.max(held.n.angle_between(n * same));
                let bend = normal_curvature(&sheet.faces[f].surface, uv, held.n, held.out);
                if let Some(bend) = bend {
                    out.curvature = out.curvature.max((bend - held.bend(held.out)).abs());
                }
            }
            out
        })
        .collect()
}
