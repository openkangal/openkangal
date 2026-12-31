// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface / surface intersection curves as NURBS: marching with a step
//! bounded by the tolerance, then an adaptive fit of the 3D curve and of its
//! two parameter-space curves (pcurves).
//!
//! **Marching** ([`march`]): from a seed refined onto both surfaces
//! ([`refine_point`]), step along `n_a × n_b`: predict `x + h·t`, refine the
//! prediction onto both surfaces inside the plane perpendicular to `t`, and
//! accept the step when the tangent turns by less than [`MAX_TURN`] and the
//! interpolation error a cubic through points of that spacing would make,
//! `5/384 · h⁴ · κ³` (κ estimated from the turn), is within `tol`; otherwise
//! shrink `h`. The march ends when it returns to the seed (closed) or leaves
//! the region (open; the end is moved onto the region's boundary), in which
//! case it also runs backwards from the seed.
//!
//! **Fitting** ([`fit_intersection`]): a cubic through the marched points
//! with chord-length parameters over `[0, 1]` (periodic when closed), and
//! two 2D curves through the points' analytic `(u, v)` on each surface at
//! the same parameters (unwrapped across seams; a pcurve that does not
//! close in the parameter plane, such as a loop around a cylinder, is
//! clamped with its ends a period apart). Every sample interval is checked
//! at its quarter points: the distance from the curve to the true
//! intersection (the point refined onto both surfaces), and the distance
//! between the curve and each surface evaluated on its pcurve. Intervals
//! beyond `tol` get the true point at their middle as a new sample, and the
//! fit is redone. The reported deviation is the largest check.
//!
//! Not done yet: surfaces tangent along or at a point of the curve (an
//! error, [`TraceError::Tangent`]), branches meeting at junction points.

use super::fit::chord_params;
use super::{Bspline, BsplineCurve, BsplineCurve2, BsplineError};
use crate::curve::nearest_periodic;
use crate::intersect::{
    refine_point, surface_surface, Aabb, Contact, IsectError, IsectGeom, SurfaceSurface,
};
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};

/// Largest turn of the tangent over one marching step (radians).
pub const MAX_TURN: f64 = 0.25;
/// Most points of one marched curve.
const MAX_POINTS: usize = 100_000;
/// Most refit rounds of [`fit_intersection`].
const MAX_ROUNDS: usize = 24;
/// Sine of the angle between the normals below which the surfaces count as
/// tangent for marching.
const MIN_SINE: f64 = 1e-6;

/// Why an intersection curve could not be traced or fitted.
#[derive(Clone, Debug, PartialEq)]
pub enum TraceError {
    InvalidSurface(&'static str),
    /// The tolerance is not finite or below [`tol::LINEAR`].
    BadTolerance,
    InvalidRegion,
    /// The seed does not refine onto both surfaces, or lies outside the
    /// region.
    SeedNotOnCurve(DVec3),
    /// The surfaces are tangent (or nearly) at `near`.
    Tangent {
        near: DVec3,
    },
    /// The step fell below the smallest step without finding the curve.
    Lost {
        near: DVec3,
    },
    /// More than the point budget.
    TooLong,
    /// The surfaces coincide.
    Coincident,
    /// Finding the branches failed.
    Isect(IsectError),
    /// Fitting failed (degenerate samples).
    Fit(BsplineError),
    /// The fit did not reach the tolerance; `deviation` is the best achieved.
    NotWithinTolerance {
        deviation: f64,
    },
}

impl std::fmt::Display for TraceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TraceError::InvalidSurface(w) => write!(f, "invalid surface: {w}"),
            TraceError::BadTolerance => write!(f, "the tolerance is not usable"),
            TraceError::InvalidRegion => write!(f, "the region is not a valid box"),
            TraceError::SeedNotOnCurve(p) => write!(f, "no intersection curve at {p}"),
            TraceError::Tangent { near } => write!(f, "the surfaces are tangent near {near}"),
            TraceError::Lost { near } => write!(f, "marching lost the curve near {near}"),
            TraceError::TooLong => write!(f, "the intersection curve is too long to trace"),
            TraceError::Coincident => write!(f, "the surfaces coincide"),
            TraceError::Isect(e) => write!(f, "intersection: {e}"),
            TraceError::Fit(e) => write!(f, "fitting: {e}"),
            TraceError::NotWithinTolerance { deviation } => {
                write!(f, "tolerance not reached (deviation {deviation:e})")
            }
        }
    }
}

impl std::error::Error for TraceError {}

impl From<BsplineError> for TraceError {
    fn from(e: BsplineError) -> Self {
        TraceError::Fit(e)
    }
}

/// A marched intersection curve: points on both surfaces in order. A closed
/// curve does not repeat its first point.
#[derive(Clone, Debug, PartialEq)]
pub struct Marched {
    pub points: Vec<DVec3>,
    pub closed: bool,
}

/// A fitted intersection curve.
#[derive(Clone, Debug, PartialEq)]
pub struct FittedIntersection {
    /// The 3D curve over `[0, 1]` (periodic when closed).
    pub curve: BsplineCurve,
    /// The curve in the analytic `(u, v)` of the first surface, same
    /// parameter: `a.eval(pcurve_a.eval(s)) ≈ curve.eval(s)`.
    pub pcurve_a: BsplineCurve2,
    /// The same on the second surface.
    pub pcurve_b: BsplineCurve2,
    pub closed: bool,
    /// The largest check distance of the fit (to the true curve, and between
    /// the curve and the surfaces on the pcurves); within the tolerance.
    pub deviation: f64,
}

fn check_inputs(a: &Surface, b: &Surface, tol: f64) -> Result<(), TraceError> {
    a.validate().map_err(TraceError::InvalidSurface)?;
    b.validate().map_err(TraceError::InvalidSurface)?;
    if !(tol.is_finite() && tol >= tol::LINEAR) {
        return Err(TraceError::BadTolerance);
    }
    Ok(())
}

/// `n_a × n_b` normalised at `p`, with the sine of the angle between the
/// normals.
fn tangent(a: &Surface, b: &Surface, p: DVec3) -> (DVec3, f64) {
    let na = a.normal(a.project(p));
    let nb = b.normal(b.project(p));
    let t = na.cross(nb);
    let s = t.length();
    (if s > 0.0 { t / s } else { DVec3::ZERO }, s)
}

/// Traces the intersection curve of `a` and `b` through `seed` (a point
/// near the curve) inside `region`; see the module documentation.
pub fn march(
    a: &Surface,
    b: &Surface,
    seed: DVec3,
    region: &Aabb,
    tol: f64,
) -> Result<Marched, TraceError> {
    check_inputs(a, b, tol)?;
    if !region.is_valid() {
        return Err(TraceError::InvalidRegion);
    }
    let x0 = refine_point(a, b, seed, None).ok_or(TraceError::SeedNotOnCurve(seed))?;
    if !region.contains(x0, 0.0) {
        return Err(TraceError::SeedNotOnCurve(seed));
    }
    let (t0, sine) = tangent(a, b, x0);
    if sine < MIN_SINE {
        return Err(TraceError::Tangent { near: x0 });
    }
    let walker = Walker {
        a,
        b,
        region,
        tol,
        h_max: (region.diagonal() / 16.0).max(10.0 * tol::LINEAR),
        h_min: 10.0 * tol::LINEAR,
    };
    let (fwd, closed) = walker.run(x0, t0)?;
    if closed {
        return Ok(Marched {
            points: fwd,
            closed: true,
        });
    }
    let (bwd, _) = walker.run(x0, -t0)?;
    let mut points: Vec<DVec3> = bwd.into_iter().skip(1).rev().collect();
    points.extend(fwd);
    Ok(Marched {
        points,
        closed: false,
    })
}

struct Walker<'a> {
    a: &'a Surface,
    b: &'a Surface,
    region: &'a Aabb,
    tol: f64,
    h_max: f64,
    h_min: f64,
}

impl Walker<'_> {
    /// Marches from `x0` along `dir`; the points and whether the curve
    /// closed.
    fn run(&self, x0: DVec3, dir: DVec3) -> Result<(Vec<DVec3>, bool), TraceError> {
        let mut pts = vec![x0];
        let mut tan = dir;
        let mut h = 0.125 * self.h_max;
        let mut travelled = 0.0;
        loop {
            if pts.len() > MAX_POINTS {
                return Err(TraceError::TooLong);
            }
            let x = *pts.last().unwrap_or(&x0);
            // Back at the seed: the seed is ahead within one step.
            let back = x0 - x;
            if pts.len() > 3
                && travelled > 2.0 * h
                && back.length() <= 1.5 * h
                && back.dot(tan) > 0.0
                && tan.dot(dir) > 0.5
            {
                let last = pts.len() - 1;
                if back.length() < 0.25 * h && last > 3 {
                    pts.pop();
                }
                return Ok((pts, true));
            }
            let (y, ty, err, turn) = self.step(x, tan, &mut h)?;
            if !self.region.contains(y, 0.0) {
                let end = self.boundary(x, y);
                if end.distance(x) > tol::LINEAR {
                    pts.push(end);
                }
                return Ok((pts, false));
            }
            travelled += y.distance(x);
            pts.push(y);
            tan = ty;
            if err < self.tol / 16.0 && turn < 0.5 * MAX_TURN {
                h = (h * 1.5).min(self.h_max);
            }
        }
    }

    /// One accepted step from `x`: the new point, its tangent, the error
    /// estimate and the turn. Shrinks `h` until the step is acceptable.
    fn step(
        &self,
        x: DVec3,
        tan: DVec3,
        h: &mut f64,
    ) -> Result<(DVec3, DVec3, f64, f64), TraceError> {
        loop {
            if *h < self.h_min {
                return Err(TraceError::Lost { near: x });
            }
            let Some(y) = refine_point(self.a, self.b, x + tan * *h, Some(tan)) else {
                *h *= 0.5;
                continue;
            };
            let chord = y - x;
            let len = chord.length();
            if len <= tol::LINEAR || chord.dot(tan) < 0.5 * len {
                *h *= 0.5;
                continue;
            }
            let (ty, sine) = tangent(self.a, self.b, y);
            if sine < MIN_SINE {
                return Err(TraceError::Tangent { near: y });
            }
            let ty = if ty.dot(tan) < 0.0 { -ty } else { ty };
            let turn = tan.angle_between(ty);
            let kappa = turn / len;
            let err = 5.0 / 384.0 * len.powi(4) * kappa.powi(3);
            if turn > MAX_TURN {
                *h *= (0.9 * MAX_TURN / turn).max(0.25);
                continue;
            }
            if err > self.tol {
                *h *= (0.9 * (self.tol / err).powf(0.25)).max(0.25);
                continue;
            }
            return Ok((y, ty, err, turn));
        }
    }

    /// The point where the curve between `x` (inside the region) and `y`
    /// (outside) crosses the region's boundary (bisection on the chord,
    /// refined onto both surfaces).
    fn boundary(&self, x: DVec3, y: DVec3) -> DVec3 {
        let along = (y - x).normalize_or_zero();
        let at = |s: f64| refine_point(self.a, self.b, x.lerp(y, s), Some(along));
        let (mut lo, mut hi) = (0.0, 1.0);
        let mut best = x;
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            match at(mid) {
                Some(p) if self.region.contains(p, 0.0) => {
                    lo = mid;
                    best = p;
                }
                _ => hi = mid,
            }
        }
        best
    }
}

/// The analytic `(u, v)` of `pts` on `s`, unwrapped along the sequence; at a
/// pole `u` is taken from the neighbour.
fn uv_along(s: &Surface, pts: &[DVec3]) -> Vec<DVec2> {
    let dom = s.domain();
    let pole: Vec<bool> = pts
        .iter()
        .map(|&p| s.pole_at(p, 10.0 * tol::LINEAR).is_some())
        .collect();
    let mut out: Vec<DVec2> = Vec::with_capacity(pts.len());
    for (k, &p) in pts.iter().enumerate() {
        let mut uv = s.project(p);
        if let Some(prev) = out.last().copied() {
            if pole[k] {
                uv.x = prev.x;
            }
            if let Some(per) = dom.u_period {
                uv.x = nearest_periodic(uv.x, prev.x, per);
            }
            if let Some(per) = dom.v_period {
                uv.y = nearest_periodic(uv.y, prev.y, per);
            }
        }
        out.push(uv);
    }
    if out.len() > 1 && pole[0] {
        out[0].x = out[1].x;
    }
    out
}

/// The pcurve through `uv` (one entry per parameter of `s`, the last the
/// return to the start when `closed`).
fn pcurve(uv: &[DVec2], s: &[f64], closed: bool) -> Result<BsplineCurve2, BsplineError> {
    let n = uv.len();
    if closed && uv[0].distance(uv[n - 1]) <= tol::CLOSE {
        return Bspline::interpolate_at(&uv[..n - 1], s, 3, true);
    }
    Bspline::interpolate_at(uv, s, 3, false)
}

/// Fits a NURBS curve and its two pcurves to a marched curve within `tol`;
/// see the module documentation.
pub fn fit_intersection(
    a: &Surface,
    b: &Surface,
    marched: &Marched,
    tol: f64,
) -> Result<FittedIntersection, TraceError> {
    check_inputs(a, b, tol)?;
    let mut pts = marched.points.clone();
    let closed = marched.closed;
    let mut best = f64::INFINITY;
    for _ in 0..MAX_ROUNDS {
        let mut ring = pts.clone();
        if closed {
            ring.push(pts[0]);
        }
        let (fit_pts, s) = chord_params(&ring, closed)?;
        let curve = Bspline::interpolate_at(&fit_pts, &s, 3, closed)?;
        let pa = pcurve(&uv_along(a, &ring), &s, closed)?;
        let pb = pcurve(&uv_along(b, &ring), &s, closed)?;
        let mut deviation: f64 = 0.0;
        let mut inserts: Vec<(usize, DVec3)> = Vec::new();
        for k in 0..s.len() - 1 {
            let mut worst: f64 = 0.0;
            for frac in [0.25, 0.5, 0.75] {
                let t = s[k] + (s[k + 1] - s[k]) * frac;
                let [c, d1, _] = curve.ders(t);
                let truth = refine_point(a, b, c, Some(d1.normalize_or_zero()))
                    .ok_or(TraceError::Lost { near: c })?;
                let da = a.eval(pa.eval(t)).distance(c);
                let db = b.eval(pb.eval(t)).distance(c);
                worst = worst.max(truth.distance(c)).max(da).max(db);
            }
            deviation = deviation.max(worst);
            if worst > tol {
                let t = 0.5 * (s[k] + s[k + 1]);
                let [c, d1, _] = curve.ders(t);
                let truth = refine_point(a, b, c, Some(d1.normalize_or_zero()))
                    .ok_or(TraceError::Lost { near: c })?;
                inserts.push((k, truth));
            }
        }
        best = best.min(deviation);
        if inserts.is_empty() {
            return Ok(FittedIntersection {
                curve,
                pcurve_a: pa,
                pcurve_b: pb,
                closed,
                deviation,
            });
        }
        if pts.len() + inserts.len() > MAX_POINTS {
            break;
        }
        let mut next = Vec::with_capacity(pts.len() + inserts.len());
        let mut it = inserts.into_iter().peekable();
        for (k, &p) in pts.iter().enumerate() {
            next.push(p);
            if let Some(&(j, q)) = it.peek() {
                if j == k {
                    next.push(q);
                    it.next();
                }
            }
        }
        pts = next;
    }
    Err(TraceError::NotWithinTolerance { deviation: best })
}

/// Every transversal intersection curve of `a` and `b` inside `region`,
/// fitted within `tol`: the branches come from
/// [`crate::intersect::surface_surface`], each is marched from a point of
/// it ([`march`]) and fitted ([`fit_intersection`]). Exact branches are
/// clipped to the region like the general ones.
pub fn intersect_surfaces(
    a: &Surface,
    b: &Surface,
    region: &Aabb,
    tol: f64,
) -> Result<Vec<FittedIntersection>, TraceError> {
    check_inputs(a, b, tol)?;
    let found = surface_surface(a, b, region).map_err(TraceError::Isect)?;
    if let SurfaceSurface::Coincident(_) = found {
        return Err(TraceError::Coincident);
    }
    let mut out: Vec<FittedIntersection> = Vec::new();
    for c in found.curves() {
        let range = c.range();
        let seed = if range[0].is_finite() && range[1].is_finite() {
            c.eval(0.5 * (range[0] + range[1]))
        } else {
            match &c.geom {
                IsectGeom::Exact { curve, .. } => curve.eval(curve.project(region.center())),
                IsectGeom::Marched(m) => m.eval(0.5 * (m.range()[0] + m.range()[1])),
            }
        };
        if !region.contains(seed, 0.0) {
            continue;
        }
        if c.contact != Contact::Transversal {
            return Err(TraceError::Tangent { near: seed });
        }
        // A branch already fitted (an exact closed curve split in the
        // region) is not traced twice.
        if out
            .iter()
            .any(|f| f.curve.closest(seed).1.distance(seed) <= tol)
        {
            continue;
        }
        let m = march(a, b, seed, region, tol)?;
        out.push(fit_intersection(a, b, &m, tol)?);
    }
    Ok(out)
}
