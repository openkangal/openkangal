// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rational tensor-product B-spline surfaces (the general NURBS face,
//! docs/design/nurbs-face.md) and the exact NURBS form of the analytic
//! surfaces.
//!
//! `S(u, v) = Σ_i Σ_j N_{i,p}(u) N_{j,q}(v) w_ij P_ij / Σ_i Σ_j N_{i,p}(u) N_{j,q}(v) w_ij`.
//! Control points are stored row by row: `P_ij` at `i·count_v + j`, `i`
//! along `u`. Each direction is either clamped (the first and last `p + 1`
//! knots equal) or periodic: then, as for curves, the last `p` rows of
//! control points (and weights) in that direction repeat the first `p` and
//! the knot spacing is periodic, so the surface closes on itself as smoothly
//! as at any simple knot.
//!
//! A clamped direction of a non-rational surface (or of a rational one whose
//! weights do not change along it) is extended past both ends of its domain
//! by [`EXTENSION`] of the domain's length, or less where it would turn back
//! over itself (`past.rs`): there the end
//! spans' polynomials continue the surface smoothly. Evaluation and
//! projection accept such parameters, so the signed distance to the surface
//! is a true distance a little beyond its boundary (intersection curves
//! traced up to the boundary of a face on the patch boundary stay on a
//! smooth surface). Faces always lie inside the domain itself.
//!
//! The analytic surfaces are surfaces of revolution of a profile in the
//! meridian half-plane (cylinder: a vertical segment, cone: a slanted one,
//! sphere and torus: circular arcs), apart from the plane (bilinear). With
//! the unit circle arc `Σ N_i w_i U_i / Σ N_i w_i` in `u` and the profile
//! `(ρ, z)` in `v`, `P_ij = O + ρ_j·(U_i.x·X + U_i.y·Y) + z_j·Z` with weights
//! `w_i·w_j` is exact, because the surface point is the product of the two
//! rational functions.

mod bends;
mod moved;
mod near;
mod past;
mod project;
mod sides;
mod tight;

use super::conic::{ArcMap, ParamMap};
use super::{
    basis_ders, basis_ders1, basis_values, Bspline, BsplineCurve, BsplineCurve2, BsplineError,
};
use crate::geom::Frame;
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

/// How far a clamped direction of a non-rational surface (or of a rational
/// one with weights constant along it) extends past each end of its domain, as a fraction of the domain's length (see the module
/// documentation).
pub const EXTENSION: f64 = 0.2;

/// A Newton step of this share of the parameter range is rounding.
const STILL: f64 = 1e-14;
/// Two searches this share of the parameter range apart lead to one point.
const SAME: f64 = 1e-8;

/// Two sheets of one surface this near to each other count as equally near
/// to a point: a swept face is within 1e-4 mm of the true sweep, so the
/// extension of one turn of a thread and the next turn differ by up to twice
/// that where they should coincide.
const TWIN: f64 = 2e2 * tol::LINEAR;

/// Most seed parameters per direction for the closest-point search.
const MAX_SEEDS: usize = 64;
/// Most sample parameters per direction for the curvature and speed bounds.
const MAX_SAMPLES: usize = 48;
/// A curvature sample whose `|Su|` or `|Sv|` is below this fraction of the
/// largest sampled one lies next to a collapsed row (a pole) or a degenerate
/// boundary; [`BsplineSurface::display_radius`] leaves it out.
const DEGENERATE: f64 = 1e-2;
/// The same fraction where the row does collapse. A surface may run into its
/// pole as a cusp (the corner of a fillet around a boss's foot), its radius
/// of curvature shrinking with the distance: that tip is small itself, and
/// must not set the chord tolerance of the whole face.
const NEAR_POLE: f64 = 0.2;

/// Why surface data or a conversion was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum SurfaceError {
    /// The knot vector of direction `dir` (0 = u, 1 = v) is not valid for
    /// the degree and the number of control points in that direction (or,
    /// periodic, the last rows of points do not repeat the first).
    Knots { dir: usize, error: BsplineError },
    /// `points` is not `count_u · count_v` long.
    PointCount { expected: usize, found: usize },
    /// A control point or weight is NaN or infinite.
    NotFinite,
    /// The weights are not one per control point.
    WeightCount { expected: usize, found: usize },
    /// Weight `index` is not positive.
    BadWeight { index: usize },
    /// Conversion: the parameter rectangle is not finite, empty, longer than
    /// a period, or leaves the surface's domain.
    BadDomain,
    /// Conversion: the analytic surface is not valid.
    InvalidSurface(&'static str),
}

impl std::fmt::Display for SurfaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SurfaceError::Knots { dir, error } => {
                let d = if *dir == 0 { "u" } else { "v" };
                write!(f, "{d} direction: {error}")
            }
            SurfaceError::PointCount { expected, found } => {
                write!(f, "{found} control points, {expected} expected")
            }
            SurfaceError::NotFinite => write!(f, "a value is not finite"),
            SurfaceError::WeightCount { expected, found } => {
                write!(f, "{found} weights, {expected} expected")
            }
            SurfaceError::BadWeight { index } => write!(f, "weight {index} is not positive"),
            SurfaceError::BadDomain => write!(f, "the parameter rectangle is not usable"),
            SurfaceError::InvalidSurface(what) => write!(f, "invalid surface: {what}"),
        }
    }
}

impl std::error::Error for SurfaceError {}

/// A rational tensor-product B-spline surface, clamped or periodic in each
/// direction; see the module documentation. Immutable and always valid.
///
/// `Debug` and `PartialEq` cover the definition only: the evaluation cache
/// (thousands of seeds) is derived from it, so it neither prints nor takes
/// part in comparisons.
#[derive(Clone)]
pub struct BsplineSurface {
    degree: [usize; 2],
    knots: [Vec<f64>; 2],
    count: [usize; 2],
    points: Vec<DVec3>,
    weights: Option<Vec<f64>>,
    periodic: [bool; 2],
    cache: Cache,
}

impl PartialEq for BsplineSurface {
    fn eq(&self, other: &Self) -> bool {
        // Unequal digests prove unequal definitions; equal ones are checked
        // field by field (a digest is not a proof of equality).
        self.cache.digest == other.cache.digest
            && self.degree == other.degree
            && self.count == other.count
            && self.periodic == other.periodic
            && self.knots == other.knots
            && self.points == other.points
            && self.weights == other.weights
    }
}

impl std::fmt::Debug for BsplineSurface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BsplineSurface")
            .field("degree", &self.degree)
            .field("count", &self.count)
            .field("periodic", &self.periodic)
            .field("knots", &self.knots)
            .field("points", &self.points)
            .field("weights", &self.weights)
            .finish_non_exhaustive()
    }
}

/// Values derived from the definition once, at construction.
#[derive(Clone, Default)]
struct Cache {
    /// The closest-point seeds, where the surface was made.
    near: Arc<near::Near>,
    /// Where it was moved from there.
    away: Option<near::Away>,
    /// Half the widest diagonal of a cell of the seed grid.
    cell: f64,
    /// A lower bound of the radii of curvature (sampled, halved for safety).
    min_radius: f64,
    /// The samples behind it on their grid.
    bending: Arc<bends::Bending>,
    /// [`Self::min_radius`] without the samples next to a collapsed row (a
    /// pole) or a degenerate boundary, where the sampled curvature of a
    /// rational patch is unreliable: the radius the display tessellation
    /// follows.
    display_radius: f64,
    /// A 128-bit digest of the definition (degrees, knots, points, weights,
    /// periodicity): equal surfaces have equal digests.
    digest: u128,
    /// Upper bounds of `|∂S/∂u|` and `|∂S/∂v|` over the domain.
    speed: [f64; 2],
    /// The extension past each end of the domain per direction.
    extend: [f64; 2],
    /// How much of `extend` is the surface carried on: beyond it the
    /// polynomials turn back over the surface (`past.rs`). Feet of points are
    /// looked for in all of it and taken up to here.
    past: [f64; 2],
    /// Boxes along the sides of the parameter rectangle, once asked for.
    sides: sides::Sides,
}

/// An analytic surface patch in exact NURBS form, with the maps from the
/// analytic parameters to the NURBS ones.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub surface: BsplineSurface,
    pub u: ParamMap,
    pub v: ParamMap,
}

impl Patch {
    /// The NURBS parameters of the analytic parameters `uv`.
    pub fn to_nurbs(&self, uv: DVec2) -> DVec2 {
        DVec2::new(self.u.to_nurbs(uv.x), self.v.to_nurbs(uv.y))
    }

    /// The analytic parameters of the NURBS parameters `st`.
    pub fn to_analytic(&self, st: DVec2) -> DVec2 {
        DVec2::new(self.u.to_analytic(st.x), self.v.to_analytic(st.y))
    }
}

/// Checks one direction's knot vector through the curve validation.
fn check_dir(
    dir: usize,
    degree: usize,
    knots: &[f64],
    n: usize,
    periodic: bool,
) -> Result<(), SurfaceError> {
    let pts = vec![DVec2::ZERO; n];
    let made = if periodic {
        Bspline::new_periodic(degree, knots.to_vec(), pts, None)
    } else {
        Bspline::new(degree, knots.to_vec(), pts, None)
    };
    made.map(|_| ())
        .map_err(|error| SurfaceError::Knots { dir, error })
}

/// `[S, Su, Sv, Suu, Suv, Svv]`.
pub type Ders2 = [DVec3; 6];

impl BsplineSurface {
    /// A surface clamped in both directions: degrees `degree = [p, q]`,
    /// `count = [n_u, n_v]` control points, clamped knot vectors of
    /// `n_u + p + 1` and `n_v + q + 1` entries, points row by row
    /// (`i·n_v + j`), weights (if any) positive, one per point.
    pub fn new(
        degree: [usize; 2],
        knots: [Vec<f64>; 2],
        count: [usize; 2],
        points: Vec<DVec3>,
        weights: Option<Vec<f64>>,
    ) -> Result<Self, SurfaceError> {
        Self::new_periodic(degree, knots, count, points, weights, [false, false])
    }

    /// A surface periodic in the directions where `periodic` is set (the
    /// full form, see the module documentation) and clamped in the others.
    pub fn new_periodic(
        degree: [usize; 2],
        knots: [Vec<f64>; 2],
        count: [usize; 2],
        points: Vec<DVec3>,
        weights: Option<Vec<f64>>,
        periodic: [bool; 2],
    ) -> Result<Self, SurfaceError> {
        for dir in 0..2 {
            check_dir(dir, degree[dir], &knots[dir], count[dir], periodic[dir])?;
        }
        let expected = count[0] * count[1];
        if points.len() != expected {
            return Err(SurfaceError::PointCount {
                expected,
                found: points.len(),
            });
        }
        if points.iter().any(|p| !p.is_finite()) {
            return Err(SurfaceError::NotFinite);
        }
        if let Some(w) = &weights {
            if w.len() != expected {
                return Err(SurfaceError::WeightCount {
                    expected,
                    found: w.len(),
                });
            }
            if w.iter().any(|w| !w.is_finite()) {
                return Err(SurfaceError::NotFinite);
            }
            if let Some(index) = w.iter().position(|&w| w <= 0.0) {
                return Err(SurfaceError::BadWeight { index });
            }
        }
        let nv = count[1];
        let at = |i: usize, j: usize| i * nv + j;
        let same = |a: usize, b: usize| {
            points[a] == points[b] && weights.as_ref().is_none_or(|w| w[a] == w[b])
        };
        let repeat = |dir: usize| SurfaceError::Knots {
            dir,
            error: BsplineError::NotPeriodic("the last control rows do not repeat the first"),
        };
        if periodic[0] {
            let (p, m) = (degree[0], count[0] - degree[0]);
            if (0..p).any(|r| (0..nv).any(|j| !same(at(m + r, j), at(r, j)))) {
                return Err(repeat(0));
            }
        }
        if periodic[1] {
            let (q, m) = (degree[1], count[1] - degree[1]);
            if (0..count[0]).any(|i| (0..q).any(|r| !same(at(i, m + r), at(i, r)))) {
                return Err(repeat(1));
            }
        }
        let mut s = BsplineSurface {
            degree,
            knots,
            count,
            points,
            weights,
            periodic,
            cache: Cache::default(),
        };
        s.cache = s.compute_cache();
        Ok(s)
    }

    pub fn degree(&self) -> [usize; 2] {
        self.degree
    }

    pub fn knots(&self, dir: usize) -> &[f64] {
        &self.knots[dir]
    }

    pub fn count(&self) -> [usize; 2] {
        self.count
    }

    /// The control points, row by row (periodic directions in full form).
    pub fn points(&self) -> &[DVec3] {
        &self.points
    }

    /// Control point `P_ij`.
    pub fn point(&self, i: usize, j: usize) -> DVec3 {
        self.points[i * self.count[1] + j]
    }

    pub fn weights(&self) -> Option<&[f64]> {
        self.weights.as_deref()
    }

    pub fn is_rational(&self) -> bool {
        self.weights.is_some()
    }

    /// Weight of control point `k` (1 for a non-rational surface).
    pub fn weight(&self, k: usize) -> f64 {
        self.weights.as_ref().map_or(1.0, |w| w[k])
    }

    pub fn periodic(&self) -> [bool; 2] {
        self.periodic
    }

    /// The period of direction `dir`, if it is periodic.
    pub fn period(&self, dir: usize) -> Option<f64> {
        self.periodic[dir].then(|| {
            let d = self.domain()[dir];
            d[1] - d[0]
        })
    }

    /// The parameter domain `[[u0, u1], [v0, v1]]`.
    pub fn domain(&self) -> [[f64; 2]; 2] {
        let d = |dir: usize| {
            let k = &self.knots[dir];
            [k[self.degree[dir]], k[self.count[dir]]]
        };
        [d(0), d(1)]
    }

    /// How far direction `dir` extends past each end of its domain (0 for
    /// periodic directions and for directions along which the weights
    /// change).
    pub fn extension(&self, dir: usize) -> f64 {
        self.cache.past[dir]
    }

    /// A lower bound of the radii of curvature over the domain (sampled
    /// principal curvatures, halved for safety; infinite when flat).
    pub fn min_radius(&self) -> f64 {
        self.cache.min_radius
    }

    /// The radius of curvature the display tessellation follows: like
    /// [`Self::min_radius`], but without the samples next to a pole or a
    /// degenerate boundary (where a rational patch's sampled curvature
    /// spikes, an IGES sphere's collapsed rows). Never below `min_radius`.
    pub fn display_radius(&self) -> f64 {
        self.cache.display_radius
    }

    /// A 128-bit digest of the definition, computed once: surfaces with
    /// equal definitions have equal digests (a cache key; never Debug text).
    pub fn digest(&self) -> u128 {
        self.cache.digest
    }

    /// Upper bounds of `|∂S/∂u|` and `|∂S/∂v|` over the domain (from the
    /// derivative's control points for non-rational surfaces, sampled with a
    /// safety factor for rational ones).
    pub fn speed_bounds(&self) -> [f64; 2] {
        self.cache.speed
    }

    /// The distinct knot values of direction `dir` inside its domain, ends
    /// included, in order.
    pub fn breaks(&self, dir: usize) -> Vec<f64> {
        let [a, b] = self.domain()[dir];
        let mut out = vec![a];
        for &k in &self.knots[dir][self.degree[dir] + 1..self.count[dir]] {
            if k > *out.last().unwrap_or(&a) && k < b {
                out.push(k);
            }
        }
        out.push(b);
        out
    }

    /// The parameter of direction `dir` brought to where the surface is
    /// defined: wrapped into `[a, b)` when periodic, otherwise clamped to the
    /// domain grown by the extension.
    pub fn param(&self, dir: usize, t: f64) -> f64 {
        let [a, b] = self.domain()[dir];
        if self.periodic[dir] {
            let r = a + (t - a).rem_euclid(b - a);
            if r >= b {
                a
            } else {
                r
            }
        } else {
            let e = self.cache.extend[dir];
            t.clamp(a - e, b + e)
        }
    }

    fn params(&self, uv: DVec2) -> DVec2 {
        DVec2::new(self.param(0, uv.x), self.param(1, uv.y))
    }

    /// Whether `uv` is inside the domain (periodic directions: always).
    pub fn contains(&self, uv: DVec2) -> bool {
        let d = self.domain();
        (0..2).all(|k| self.periodic[k] || (uv[k] >= d[k][0] && uv[k] <= d[k][1]))
    }

    /// Whether `uv` is inside the domain grown by `frac` times the
    /// extension (periodic directions: always).
    pub fn within(&self, uv: DVec2, frac: f64) -> bool {
        let d = self.domain();
        (0..2).all(|k| {
            let e = frac * self.cache.past[k] + tol::PARAM * (d[k][1] - d[k][0]);
            self.periodic[k] || (uv[k] >= d[k][0] - e && uv[k] <= d[k][1] + e)
        })
    }

    /// Whether `uv` is at the limit of where the surface is defined (the
    /// domain grown by the extension) in a non-periodic direction: a point
    /// projecting there may be past the surface's edge.
    pub fn at_limit(&self, uv: DVec2) -> bool {
        let d = self.domain();
        (0..2).any(|k| {
            let e = self.cache.past[k];
            let tol = tol::PARAM * (d[k][1] - d[k][0]);
            !self.periodic[k] && (uv[k] <= d[k][0] - e + tol || uv[k] >= d[k][1] + e - tol)
        })
    }

    fn span(&self, dir: usize, t: f64) -> usize {
        let p = self.degree[dir];
        let n = self.count[dir];
        let k = &self.knots[dir][p..n];
        (k.partition_point(|&u| u <= t) + p)
            .saturating_sub(1)
            .clamp(p, n - 1)
    }

    /// Partial derivatives `A[du][dv]` of the weighted points and `W[du][dv]`
    /// of the weights up to order two, at parameters already brought into
    /// the defined range. Summed along `v` within a row of control points,
    /// then over the rows.
    fn hom(&self, uv: DVec2) -> ([[DVec3; 3]; 3], [[f64; 3]; 3]) {
        let [p, q] = self.degree;
        let (su, sv) = (self.span(0, uv.x), self.span(1, uv.y));
        let bu = basis_ders(&self.knots[0], p, su, uv.x);
        let bv = basis_ders(&self.knots[1], q, sv, uv.y);
        let mut a = [[DVec3::ZERO; 3]; 3];
        let mut w = [[0.0; 3]; 3];
        for r in 0..=p {
            let (row, weights) = self.row(su - p + r, sv - q, q);
            let (mut a0, mut a1, mut a2) = (DVec3::ZERO, DVec3::ZERO, DVec3::ZERO);
            let (mut w0, mut w1, mut w2) = (0.0, 0.0, 0.0);
            let along = bv[0].iter().zip(&bv[1]).zip(&bv[2]);
            if let Some(weights) = weights {
                for (((b0, b1), b2), (&point, &weight)) in along.zip(row.iter().zip(weights)) {
                    let weighted = point * weight;
                    a0 += weighted * *b0;
                    a1 += weighted * *b1;
                    a2 += weighted * *b2;
                    w0 += weight * b0;
                    w1 += weight * b1;
                    w2 += weight * b2;
                }
            } else {
                for (((b0, b1), b2), &point) in along.zip(row) {
                    a0 += point * *b0;
                    a1 += point * *b1;
                    a2 += point * *b2;
                }
            }
            let (n0, n1, n2) = (bu[0][r], bu[1][r], bu[2][r]);
            a[0][0] += a0 * n0;
            a[0][1] += a1 * n0;
            a[0][2] += a2 * n0;
            a[1][0] += a0 * n1;
            a[1][1] += a1 * n1;
            a[2][0] += a0 * n2;
            if self.weights.is_some() {
                w[0][0] += w0 * n0;
                w[0][1] += w1 * n0;
                w[0][2] += w2 * n0;
                w[1][0] += w0 * n1;
                w[1][1] += w1 * n1;
                w[2][0] += w0 * n2;
            }
        }
        (a, w)
    }

    /// The `q + 1` control points of row `i` from column `j`, and their
    /// weights.
    #[inline]
    fn row(&self, i: usize, j: usize, q: usize) -> (&[DVec3], Option<&[f64]>) {
        let from = i * self.count[1] + j;
        let range = from..from + q + 1;
        let weights = self.weights.as_ref().map(|w| &w[range.clone()]);
        (&self.points[range], weights)
    }

    /// `[S, Su, Sv, Suu, Suv, Svv]` at `uv` (brought into the defined range
    /// by [`BsplineSurface::param`]; one-sided at knots, from the span to the
    /// right).
    pub fn ders2(&self, uv: DVec2) -> Ders2 {
        let (a, w) = self.hom(self.params(uv));
        if self.weights.is_none() {
            return [a[0][0], a[1][0], a[0][1], a[2][0], a[1][1], a[0][2]];
        }
        let w0 = w[0][0];
        let s = a[0][0] / w0;
        let su = (a[1][0] - s * w[1][0]) / w0;
        let sv = (a[0][1] - s * w[0][1]) / w0;
        let suu = (a[2][0] - su * (2.0 * w[1][0]) - s * w[2][0]) / w0;
        let suv = (a[1][1] - su * w[0][1] - sv * w[1][0] - s * w[1][1]) / w0;
        let svv = (a[0][2] - sv * (2.0 * w[0][1]) - s * w[0][2]) / w0;
        [s, su, sv, suu, suv, svv]
    }

    /// `[S, ∂S/∂u, ∂S/∂v]` at `uv`.
    pub fn ders(&self, uv: DVec2) -> [DVec3; 3] {
        let uv = self.params(uv);
        let [p, q] = self.degree;
        let (su, sv) = (self.span(0, uv.x), self.span(1, uv.y));
        let bu = basis_ders1(&self.knots[0], p, su, uv.x);
        let bv = basis_ders1(&self.knots[1], q, sv, uv.y);
        let (mut a, mut au, mut av) = (DVec3::ZERO, DVec3::ZERO, DVec3::ZERO);
        let (mut w, mut wu, mut wv) = (0.0, 0.0, 0.0);
        for r in 0..=p {
            let (row, weights) = self.row(su - p + r, sv - q, q);
            let (mut a0, mut a1) = (DVec3::ZERO, DVec3::ZERO);
            let along = bv[0].iter().zip(&bv[1]);
            let (n0, n1) = (bu[0][r], bu[1][r]);
            if let Some(weights) = weights {
                let (mut w0, mut w1) = (0.0, 0.0);
                for ((b0, b1), (&point, &weight)) in along.zip(row.iter().zip(weights)) {
                    let weighted = point * weight;
                    a0 += weighted * *b0;
                    a1 += weighted * *b1;
                    w0 += weight * b0;
                    w1 += weight * b1;
                }
                w += w0 * n0;
                wu += w0 * n1;
                wv += w1 * n0;
            } else {
                for ((b0, b1), &point) in along.zip(row) {
                    a0 += point * *b0;
                    a1 += point * *b1;
                }
            }
            a += a0 * n0;
            au += a0 * n1;
            av += a1 * n0;
        }
        if self.weights.is_none() {
            return [a, au, av];
        }
        let s = a / w;
        [s, (au - s * wu) / w, (av - s * wv) / w]
    }

    pub fn eval(&self, uv: DVec2) -> DVec3 {
        let uv = self.params(uv);
        let [p, q] = self.degree;
        let (su, sv) = (self.span(0, uv.x), self.span(1, uv.y));
        let bu = basis_values(&self.knots[0], p, su, uv.x);
        let bv = basis_values(&self.knots[1], q, sv, uv.y);
        let (mut a, mut w) = (DVec3::ZERO, 0.0);
        for (r, n) in bu.iter().enumerate().take(p + 1) {
            let (row, weights) = self.row(su - p + r, sv - q, q);
            let mut across = DVec3::ZERO;
            if let Some(weights) = weights {
                let mut sum = 0.0;
                for ((b, &point), weight) in bv.iter().zip(row).zip(weights) {
                    across += point * (b * weight);
                    sum += b * weight;
                }
                w += sum * n;
            } else {
                for (b, &point) in bv.iter().zip(row) {
                    across += point * *b;
                }
            }
            a += across * *n;
        }
        if self.weights.is_some() {
            a / w
        } else {
            a
        }
    }

    /// First partial derivatives `[∂S/∂u, ∂S/∂v]`.
    pub fn d1(&self, uv: DVec2) -> [DVec3; 2] {
        let [_, su, sv] = self.ders(uv);
        [su, sv]
    }

    /// Second partial derivatives `[∂²S/∂u², ∂²S/∂u∂v, ∂²S/∂v²]`.
    pub fn d2(&self, uv: DVec2) -> [DVec3; 3] {
        let d = self.ders2(uv);
        [d[3], d[4], d[5]]
    }

    /// Unit normal `∂S/∂u × ∂S/∂v` normalised. Where the parametrisation is
    /// degenerate (a pole of a sphere patch, a cone apex, a collapsed row)
    /// the normal is the limit taken a little way into the domain; zero when
    /// even that fails.
    pub fn normal(&self, uv: DVec2) -> DVec3 {
        let uv = self.params(uv);
        let [su, sv] = self.d1(uv);
        let n = su.cross(sv);
        let scale = su.length() * sv.length();
        if scale > 0.0 && n.length() > 1e-12 * scale {
            return n.normalize();
        }
        let [du, dv] = self.domain();
        let mid = DVec2::new(0.5 * (du[0] + du[1]), 0.5 * (dv[0] + dv[1]));
        for f in [1e-7, 1e-5, 1e-3] {
            let q = uv + (mid - uv) * f;
            let [a, b] = self.d1(q);
            let n = a.cross(b);
            if n.length() > 1e-12 * (a.length() * b.length()).max(1e-300) {
                return n.normalize();
            }
        }
        DVec3::ZERO
    }

    /// The principal curvatures `(κ1, κ2)` at `uv`, signed against the
    /// normal (`κ1 ≤ κ2`); `None` where the parametrisation is degenerate.
    pub fn curvatures(&self, uv: DVec2) -> Option<(f64, f64)> {
        let [_, su, sv, suu, suv, svv] = self.ders2(uv);
        let cross = su.cross(sv);
        let len = cross.length();
        if len <= 1e-12 * (su.length() * sv.length()).max(1e-300) {
            return None;
        }
        let n = cross / len;
        let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
        let (l, m, nn) = (suu.dot(n), suv.dot(n), svv.dot(n));
        let det = e * g - f * f;
        let k = (l * nn - m * m) / det;
        let h = (e * nn - 2.0 * f * m + g * l) / (2.0 * det);
        let disc = (h * h - k).max(0.0).sqrt();
        Some((h - disc, h + disc))
    }

    /// The box of the control points; it contains the surface over its
    /// domain (positive weights keep the surface in their convex hull).
    pub fn bbox(&self) -> (DVec3, DVec3) {
        let first = self.points[0];
        self.points
            .iter()
            .fold((first, first), |(lo, hi), &p| (lo.min(p), hi.max(p)))
    }

    /// Sample parameters of direction `dir`: every knot span divided into
    /// `per` pieces, fewer when that would exceed `cap` in all.
    fn samples(&self, dir: usize, per: usize, cap: usize) -> Vec<f64> {
        let b = self.breaks(dir);
        let spans = b.len() - 1;
        let k = (cap / spans.max(1)).clamp(1, per.max(1));
        let mut out = vec![b[0]];
        for w in b.windows(2) {
            for j in 1..=k {
                out.push(if j == k {
                    w[1]
                } else {
                    w[0] + (w[1] - w[0]) * j as f64 / k as f64
                });
            }
        }
        out
    }

    /// The seeds' parameters in direction `dir`: those of the domain, and one
    /// for every length of its end span as far out as intersections are
    /// followed (half the extension). From the domain's edge the search does
    /// not reach a place several spans past it: the end of a volute's scroll,
    /// extended, passes over its start, and a point of the one must not get the
    /// parameters of the other.
    fn seed_samples(&self, dir: usize, per: usize) -> Vec<f64> {
        let inside = self.samples(dir, per, MAX_SEEDS);
        let b = self.breaks(dir);
        let reach = 0.5 * self.cache.extend[dir];
        let past = |span: f64| {
            (1..)
                .map(move |k| k as f64 * span)
                .take_while(move |x| *x <= reach)
        };
        let mut out: Vec<f64> = past(b[1] - b[0])
            .take(MAX_SEEDS / 4)
            .map(|x| b[0] - x)
            .collect();
        out.reverse();
        out.extend(inside);
        let n = b.len() - 1;
        out.extend(past(b[n] - b[n - 1]).take(MAX_SEEDS / 4).map(|x| b[n] + x));
        out
    }

    /// Whether a row of control points along `dir` at an end of the other
    /// direction is one point.
    fn collapses(&self, dir: usize) -> bool {
        let [nu, nv] = self.count;
        let at = |i: usize, j: usize| if dir == 0 { (i, j) } else { (j, i) };
        let (along, across) = if dir == 0 { (nu, nv) } else { (nv, nu) };
        !self.periodic[1 - dir]
            && [0, across - 1].iter().any(|&j| {
                let (u0, v0) = at(0, j);
                let p = self.point(u0, v0);
                (1..along).all(|i| {
                    let (u, v) = at(i, j);
                    self.point(u, v).distance(p) <= tol::LINEAR
                })
            })
    }

    fn compute_cache(&self) -> Cache {
        let mut cache = Cache::default();
        // Extension of the clamped directions of polynomial surfaces, and of
        // rational ones along which the weights do not change (the
        // denominator then stays what it is at the domain's end).
        for dir in 0..2 {
            if !self.periodic[dir] && self.weights_constant_along(dir) {
                let d = self.domain()[dir];
                cache.extend[dir] = EXTENSION * (d[1] - d[0]);
            }
        }
        // `param` reads the extension: set it before evaluating.
        let mut probe = self.clone();
        probe.cache = cache.clone();
        for dir in 0..2 {
            if cache.extend[dir] > 0.0 {
                cache.past[dir] = probe.past_ends(dir, cache.extend[dir]);
            }
        }
        probe.cache = cache.clone();
        let [p, q] = self.degree;
        let us = probe.seed_samples(0, 2 * p + 2);
        let vs = probe.seed_samples(1, 2 * q + 2);
        let mut seeds = Vec::with_capacity(us.len() * vs.len());
        for &u in &us {
            for &v in &vs {
                let uv = DVec2::new(u, v);
                seeds.push((uv, probe.eval(uv)));
            }
        }
        cache.cell = (vs.len()..seeds.len())
            .filter(|i| i % vs.len() > 0)
            .map(|i| {
                let at = |j: usize| seeds[j].1;
                let (a, b) = (i - vs.len(), i - 1);
                0.5 * at(i).distance(at(a - 1)).max(at(a).distance(at(b)))
            })
            .fold(0.0, f64::max);
        let bends = tight::bends(&seeds, vs.len())
            .into_iter()
            .map(|bend| probe.with_looks(bend))
            .collect();
        cache.near = Arc::new(near::Near {
            groups: seed_groups(&seeds),
            bends,
            seeds: seeds.into_iter().map(|s| s.1).collect(),
            grid: [us, vs],
        });
        // Curvature and (for rational surfaces) speed samples.
        let us = probe.samples(0, 4, MAX_SAMPLES);
        let vs = probe.samples(1, 4, MAX_SAMPLES);
        let mut kmax: f64 = 0.0;
        let mut speed: [f64; 2] = [0.0; 2];
        // (largest principal curvature, |Su|, |Sv|) of every sample.
        let mut ks: Vec<(f64, f64, f64)> = Vec::new();
        let mut found = Vec::with_capacity(us.len() * vs.len());
        for &u in &us {
            for &v in &vs {
                let uv = DVec2::new(u, v);
                let [su, sv] = probe.d1(uv);
                let bent = probe.curvatures(uv);
                found.push(([su, sv], bent.map(|(k1, k2)| k1.abs().max(k2.abs()))));
                if let Some((k1, k2)) = bent {
                    kmax = kmax.max(k1.abs()).max(k2.abs());
                    ks.push((k1.abs().max(k2.abs()), su.length(), sv.length()));
                }
                speed[0] = speed[0].max(su.length());
                speed[1] = speed[1].max(sv.length());
            }
        }
        cache.min_radius = bends::radius(kmax);
        cache.bending = Arc::new(bends::Bending::new([us, vs], &found, kmax));
        // Next to a collapsed row a derivative almost vanishes and the
        // curvature formula divides by it: leave those samples out.
        let least = [0, 1].map(|dir| {
            let share = if self.collapses(dir) {
                NEAR_POLE
            } else {
                DEGENERATE
            };
            share * speed[dir]
        });
        let regular = |a: f64, b: f64| a >= least[0] && b >= least[1];
        let kdisplay = ks
            .iter()
            .filter(|&&(_, a, b)| regular(a, b))
            .fold(0.0f64, |m, &(k, _, _)| m.max(k));
        cache.display_radius = bends::radius(kdisplay).max(cache.min_radius);
        cache.digest = self.definition_digest();
        cache.speed = if self.is_rational() {
            [2.0 * speed[0], 2.0 * speed[1]]
        } else {
            [self.hodograph_bound(0), self.hodograph_bound(1)]
        };
        cache
    }

    /// The digest of the definition (see [`Self::digest`]).
    fn definition_digest(&self) -> u128 {
        use std::hash::{Hash, Hasher};
        let feed = |h: &mut std::collections::hash_map::DefaultHasher| {
            (self.degree, self.count, self.periodic).hash(h);
            for k in &self.knots {
                k.len().hash(h);
                k.iter().for_each(|x| x.to_bits().hash(h));
            }
            self.points
                .iter()
                .for_each(|p| p.to_array().map(f64::to_bits).hash(h));
            match &self.weights {
                Some(w) => {
                    1u8.hash(h);
                    w.iter().for_each(|x| x.to_bits().hash(h));
                }
                None => 0u8.hash(h),
            }
        };
        let mut a = std::collections::hash_map::DefaultHasher::new();
        let mut b = std::collections::hash_map::DefaultHasher::new();
        0x5au8.hash(&mut b);
        feed(&mut a);
        feed(&mut b);
        (u128::from(a.finish()) << 64) | u128::from(b.finish())
    }

    /// For a non-rational surface: the largest control point of the
    /// derivative in direction `dir`, `p·|P_{i+1} − P_i| / (u_{i+p+1} − u_{i+1})`
    /// (the derivative lies in their convex hull).
    fn hodograph_bound(&self, dir: usize) -> f64 {
        let p = self.degree[dir];
        let k = &self.knots[dir];
        let [nu, nv] = self.count;
        let mut best: f64 = 0.0;
        let n = self.count[dir];
        for i in 0..n - 1 {
            let den = k[i + p + 1] - k[i + 1];
            if den <= 0.0 {
                continue;
            }
            let other = if dir == 0 { nv } else { nu };
            for j in 0..other {
                let (a, b) = if dir == 0 {
                    (self.point(i, j), self.point(i + 1, j))
                } else {
                    (self.point(j, i), self.point(j, i + 1))
                };
                best = best.max(p as f64 * a.distance(b) / den);
            }
        }
        best
    }

    /// The curve of the surface at the fixed parameter `t` of direction
    /// `dir`: `iso(0, u)` runs along `v` (`iso(0, u).eval(v) = S(u, v)`),
    /// `iso(1, v)` along `u`. Exact (rational when the surface is), with
    /// the knots and periodicity of the other direction.
    pub fn iso(&self, dir: usize, t: f64) -> Result<BsplineCurve, BsplineError> {
        let t = self.param(dir, t);
        let other = 1 - dir;
        let p = self.degree[dir];
        let span = self.span(dir, t);
        let b = basis_values(&self.knots[dir], p, span, t);
        let n = self.count[other];
        let mut points = Vec::with_capacity(n);
        let mut weights = Vec::with_capacity(n);
        for k in 0..n {
            let (mut a, mut w) = (DVec3::ZERO, 0.0);
            for (r, i) in (span - p..=span).enumerate() {
                let idx = if dir == 0 {
                    i * self.count[1] + k
                } else {
                    k * self.count[1] + i
                };
                let wk = self.weight(idx) * b[r];
                a += self.points[idx] * wk;
                w += wk;
            }
            points.push(a / w);
            weights.push(w);
        }
        let weights = self.is_rational().then_some(weights);
        let (deg, knots) = (self.degree[other], self.knots[other].clone());
        if self.periodic[other] {
            Bspline::new_periodic(deg, knots, points, weights)
        } else {
            Bspline::new(deg, knots, points, weights)
        }
    }

    /// The curves of the control net along direction `dir` (one per index
    /// of the other direction), with their weights.
    fn lines(&self, dir: usize) -> Result<Vec<BsplineCurve>, SurfaceError> {
        let other = 1 - dir;
        let n = self.count[dir];
        (0..self.count[other])
            .map(|k| {
                let idx = |i: usize| {
                    if dir == 0 {
                        i * self.count[1] + k
                    } else {
                        k * self.count[1] + i
                    }
                };
                let points = (0..n).map(|i| self.points[idx(i)]).collect();
                let weights = self
                    .weights
                    .as_ref()
                    .map(|w| (0..n).map(|i| w[idx(i)]).collect());
                let knots = self.knots[dir].clone();
                let made = if self.periodic[dir] {
                    Bspline::new_periodic(self.degree[dir], knots, points, weights)
                } else {
                    Bspline::new(self.degree[dir], knots, points, weights)
                };
                made.map_err(|error| SurfaceError::Knots { dir, error })
            })
            .collect()
    }

    /// The surface whose lines along `dir` are `lines` (all with the same
    /// knots), the other direction as in `self`.
    fn with_lines(&self, dir: usize, lines: &[BsplineCurve]) -> Result<Self, SurfaceError> {
        let other = 1 - dir;
        let first = lines.first().ok_or(SurfaceError::BadDomain)?;
        let n = first.points().len();
        let m = lines.len();
        let mut count = self.count;
        count[dir] = n;
        let mut points = vec![DVec3::ZERO; n * m];
        let mut weights = first.is_rational().then(|| vec![1.0; n * m]);
        for (k, line) in lines.iter().enumerate() {
            if line.knots() != first.knots() || line.points().len() != n {
                return Err(SurfaceError::Knots {
                    dir,
                    error: BsplineError::BadParameter,
                });
            }
            for i in 0..n {
                let idx = if dir == 0 {
                    i * count[1] + k
                } else {
                    k * count[1] + i
                };
                points[idx] = line.points()[i];
                if let Some(w) = &mut weights {
                    w[idx] = line.weight(i);
                }
            }
        }
        let mut degree = self.degree;
        degree[dir] = first.degree();
        let mut knots = self.knots.clone();
        knots[dir] = first.knots().to_vec();
        let mut periodic = self.periodic;
        periodic[dir] = first.is_periodic();
        let _ = other;
        BsplineSurface::new_periodic(degree, knots, count, points, weights, periodic)
    }

    fn map_lines(
        &self,
        dir: usize,
        f: impl Fn(&BsplineCurve) -> Result<BsplineCurve, BsplineError>,
    ) -> Result<Self, SurfaceError> {
        let lines = self
            .lines(dir)?
            .iter()
            .map(&f)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| SurfaceError::Knots { dir, error })?;
        self.with_lines(dir, &lines)
    }

    /// The same surface with the knot `t` of direction `dir` inserted
    /// `times` times (Boehm, on the homogeneous net; exact). A periodic
    /// direction becomes clamped (opened at the start of its domain).
    pub fn insert_knot(&self, dir: usize, t: f64, times: usize) -> Result<Self, SurfaceError> {
        self.map_lines(dir, |c| c.insert_knot(t, times))
    }

    /// The same surface with the degree of direction `dir` raised by `times`
    /// (exact).
    pub fn elevate(&self, dir: usize, times: usize) -> Result<Self, SurfaceError> {
        if times == 0 {
            return Ok(self.clone());
        }
        self.map_lines(dir, |c| c.elevate(times))
    }

    /// The two pieces of the surface on either side of the parameter `t` of
    /// direction `dir` (a periodic direction is opened at the start of its
    /// domain first).
    pub fn split(&self, dir: usize, t: f64) -> Result<(Self, Self), SurfaceError> {
        let lines = self.lines(dir)?;
        let mut lo = Vec::with_capacity(lines.len());
        let mut hi = Vec::with_capacity(lines.len());
        for c in &lines {
            let (a, b) = c
                .split(t)
                .map_err(|error| SurfaceError::Knots { dir, error })?;
            lo.push(a);
            hi.push(b);
        }
        Ok((self.with_lines(dir, &lo)?, self.with_lines(dir, &hi)?))
    }

    /// The piece of the surface over `u × v`, clamped in both directions
    /// with that domain. A periodic direction's range may cross the seam
    /// (at most one period long).
    pub fn sub_patch(&self, u: [f64; 2], v: [f64; 2]) -> Result<Self, SurfaceError> {
        self.map_lines(0, |c| c.segment(u[0], u[1]))?
            .map_lines(1, |c| c.segment(v[0], v[1]))
    }

    /// The surface with direction `dir` reversed: `S̃(u, v) = S(a + b − u, v)`
    /// for `dir = 0` (same domain); the normal flips.
    pub fn reversed(&self, dir: usize) -> Self {
        self.map_lines(dir, |c| Ok(c.reversed()))
            .unwrap_or_else(|_| self.clone())
    }

    /// Whether this is `other` with one direction reversed or the two
    /// exchanged. Making those surfaces takes long (each comes with its
    /// seeds for the closest-point search), so they are made only when the
    /// control points say that one of them would be this surface.
    pub fn is_turned(&self, other: &Self) -> bool {
        let same_net = self.degree == other.degree
            && self.count == other.count
            && self.periodic == other.periodic;
        let [nu, nv] = self.count;
        let net = |at: &dyn Fn(usize, usize) -> DVec3| {
            (0..nu).all(|i| (0..nv).all(|j| self.point(i, j) == at(i, j)))
        };
        // Reversed, a periodic direction starts at another control point.
        let reversed = |dir: usize| {
            let turned = |i: usize, j: usize| match dir {
                0 => other.point(nu - 1 - i, j),
                _ => other.point(i, nv - 1 - j),
            };
            same_net && (self.periodic[dir] || net(&turned)) && *self == other.reversed(dir)
        };
        let swapped = self.count == [other.count[1], other.count[0]]
            && net(&|i, j| other.point(j, i))
            && *self == other.transposed();
        swapped || reversed(0) || reversed(1)
    }

    /// The parameter of direction `dir` after [`BsplineSurface::reversed`].
    pub fn reversed_param(&self, dir: usize, t: f64) -> f64 {
        let [a, b] = self.domain()[dir];
        a + b - t
    }

    /// The surface with `u` and `v` exchanged: `S̃(v, u) = S(u, v)`; the
    /// normal flips.
    pub fn transposed(&self) -> Self {
        let [nu, nv] = self.count;
        let mut points = Vec::with_capacity(nu * nv);
        let mut weights = self.weights.as_ref().map(|_| Vec::with_capacity(nu * nv));
        for j in 0..nv {
            for i in 0..nu {
                points.push(self.point(i, j));
                if let Some(w) = &mut weights {
                    w.push(self.weight(i * nv + j));
                }
            }
        }
        BsplineSurface::new_periodic(
            [self.degree[1], self.degree[0]],
            [self.knots[1].clone(), self.knots[0].clone()],
            [nv, nu],
            points,
            weights,
            [self.periodic[1], self.periodic[0]],
        )
        .unwrap_or_else(|_| self.clone())
    }

    /// The surface with every control point mapped by the affine map `f`
    /// (exact: rigid motions, mirrors, scalings, also non-uniform). With
    /// `flip` the `v` direction is reversed, which keeps the normal on the
    /// mapped side under a mirror; the parameters then follow
    /// [`BsplineSurface::reversed_param`] in `v`.
    pub fn map(&self, f: impl Fn(DVec3) -> DVec3, flip: bool) -> Self {
        let mapped = BsplineSurface::new_periodic(
            self.degree,
            self.knots.clone(),
            self.count,
            self.points.iter().map(|&p| f(p)).collect(),
            self.weights.clone(),
            self.periodic,
        )
        .unwrap_or_else(|_| self.clone());
        if flip {
            mapped.reversed(1)
        } else {
            mapped
        }
    }

    /// The exact NURBS form of `surface` over the analytic parameter
    /// rectangle `u × v` (both finite and increasing; a periodic direction
    /// at most one period; the sphere's `v` within `[−π/2, π/2]`, the cone's
    /// `v` on one nappe), with the parameter maps.
    pub fn from_surface(
        surface: &Surface,
        u: [f64; 2],
        v: [f64; 2],
    ) -> Result<Patch, SurfaceError> {
        surface.validate().map_err(SurfaceError::InvalidSurface)?;
        let ok = |r: [f64; 2]| r[0].is_finite() && r[1].is_finite() && r[1] > r[0];
        if !ok(u) || !ok(v) {
            return Err(SurfaceError::BadDomain);
        }
        let dom = surface.domain();
        let turn = |r: [f64; 2]| r[1] - r[0] <= TAU * (1.0 + 1e-12);
        if dom.u_period.is_some() && !turn(u) || dom.v_period.is_some() && !turn(v) {
            return Err(SurfaceError::BadDomain);
        }
        // Bounded directions (the sphere's latitude, the cone's nappe) keep
        // within the domain; periodic ones only within one period.
        let eps = 1e-12;
        let v = if dom.v_period.is_some() {
            v
        } else {
            if v[0] < dom.v[0] - eps || v[1] > dom.v[1] + eps {
                return Err(SurfaceError::BadDomain);
            }
            [v[0].max(dom.v[0]), v[1].min(dom.v[1])]
        };
        if v[1] <= v[0] {
            return Err(SurfaceError::BadDomain);
        }
        let bad = |e: BsplineError| SurfaceError::Knots { dir: 1, error: e };
        match surface {
            Surface::Extrusion(_) => Err(SurfaceError::InvalidSurface(
                "an extruded spline is converted from its 2D curve, not here",
            )),
            Surface::Sweep(_) => Err(SurfaceError::InvalidSurface(
                "a swept fillet or chamfer surface has no clamped form yet",
            )),
            Surface::Bspline(s) => s.sub_patch(u, v).map(|surface| Patch {
                surface,
                u: ParamMap::Same,
                v: ParamMap::Same,
            }),
            Surface::Plane(pl) => {
                let at = |a: f64, b: f64| pl.origin + pl.x * a + pl.y * b;
                let s = BsplineSurface::new(
                    [1, 1],
                    [vec![u[0], u[0], u[1], u[1]], vec![v[0], v[0], v[1], v[1]]],
                    [2, 2],
                    vec![
                        at(u[0], v[0]),
                        at(u[0], v[1]),
                        at(u[1], v[0]),
                        at(u[1], v[1]),
                    ],
                    None,
                )?;
                Ok(Patch {
                    surface: s,
                    u: ParamMap::Same,
                    v: ParamMap::Same,
                })
            }
            Surface::Cylinder(c) => {
                let prof = Bspline::line_segment(
                    DVec2::new(c.radius, v[0]),
                    DVec2::new(c.radius, v[1]),
                    v[0],
                    v[1],
                )
                .map_err(bad)?;
                revolve(&c.frame, u, &prof, ParamMap::Same)
            }
            Surface::Cone(c) => {
                let prof = Bspline::line_segment(
                    DVec2::new(c.radius_at(v[0]).max(0.0), v[0]),
                    DVec2::new(c.radius_at(v[1]).max(0.0), v[1]),
                    v[0],
                    v[1],
                )
                .map_err(bad)?;
                revolve(&c.frame, u, &prof, ParamMap::Same)
            }
            Surface::Sphere(s) => {
                let (lo, hi) = (v[0].max(-FRAC_PI_2), v[1].min(FRAC_PI_2));
                let prof = Bspline::circle_arc(DVec2::ZERO, DVec2::X, DVec2::Y, s.radius, lo, hi)
                    .map_err(bad)?;
                revolve(&s.frame, u, &prof, ParamMap::Arc(ArcMap::new(lo, hi - lo)))
            }
            Surface::Torus(t) => {
                let prof = Bspline::circle_arc(
                    DVec2::new(t.major, 0.0),
                    DVec2::X,
                    DVec2::Y,
                    t.minor,
                    v[0],
                    v[1],
                )
                .map_err(bad)?;
                let span = (v[1] - v[0]).min(TAU);
                revolve(&t.frame, u, &prof, ParamMap::Arc(ArcMap::new(v[0], span)))
            }
        }
    }
}

/// The surface of revolution of the meridian profile `(ρ, z)` around the
/// frame's `z` axis, angles `u`.
/// Runs of consecutive seeds (`seeds` go row by row along `u`, so a run is
/// a strip of a few rows) with their bounding spheres, about `√n` runs of
/// `√n` seeds; a single run for small grids.
fn seed_groups(seeds: &[(DVec2, DVec3)]) -> Vec<(DVec3, f64, usize, usize)> {
    let size = ((seeds.len() as f64).sqrt().ceil() as usize).max(64);
    seeds
        .chunks(size)
        .enumerate()
        .map(|(k, c)| {
            let centre = c.iter().map(|x| x.1).sum::<DVec3>() / c.len() as f64;
            let radius = c.iter().map(|x| x.1.distance(centre)).fold(0.0, f64::max);
            (centre, radius, size * k, size * k + c.len())
        })
        .collect()
}

fn revolve(
    frame: &Frame,
    u: [f64; 2],
    profile: &BsplineCurve2,
    vmap: ParamMap,
) -> Result<Patch, SurfaceError> {
    let circle = Bspline::circle_arc(DVec2::ZERO, DVec2::X, DVec2::Y, 1.0, u[0], u[1])
        .map_err(|error| SurfaceError::Knots { dir: 0, error })?;
    let (nu, nv) = (circle.points().len(), profile.points().len());
    let mut points = Vec::with_capacity(nu * nv);
    let mut weights = Vec::with_capacity(nu * nv);
    for (i, c) in circle.points().iter().enumerate() {
        for (j, m) in profile.points().iter().enumerate() {
            points.push(frame.origin + (frame.x * c.x + frame.y * c.y) * m.x + frame.z * m.y);
            weights.push(circle.weight(i) * profile.weight(j));
        }
    }
    let surface = BsplineSurface::new(
        [circle.degree(), profile.degree()],
        [circle.knots().to_vec(), profile.knots().to_vec()],
        [nu, nv],
        points,
        Some(weights),
    )?;
    Ok(Patch {
        surface,
        u: ParamMap::Arc(ArcMap::new(u[0], (u[1] - u[0]).min(TAU))),
        v: vmap,
    })
}
