// SPDX-License-Identifier: AGPL-3.0-or-later
//! Swept surfaces: the faces of a fillet or chamfer along a closed chain of
//! general edges (docs/design/fillet-general.md).
//!
//! A [`SweepSurface`] is a rational B-spline surface of degree 3 (periodic)
//! along the chain and degree 2 across it, with three rows of control
//! points: `S(u, v) = Σ b_j(v)·X_j(u) / Σ b_j(v)·W_j(u)` where `b_j` are the
//! quadratic Bernstein polynomials and `(X_j, W_j)` the homogeneous rows,
//! each a periodic cubic B-spline interpolating sampled sections. A section
//! is a circular arc (a rational quadratic Bezier, end weights 1) for a
//! fillet and a segment for a chamfer. Rows 0 and 2 have weight 1: they are
//! the contact curves, plain B-spline curves ([`SweepSurface::row`]).
//!
//! The parameters are `u ∈ [0, period)` (periodic) and `v ∈ [0, 1]`.

use crate::bspline::{Bspline, BsplineCurve, BsplineError, BsplineSurface};
use crate::revolved_sweep::Revolved;
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::sync::Arc;

/// See the module documentation.
///
/// `Debug` and `PartialEq` cover the definition only (rows, middle weight,
/// period, joints); the projection seeds, their groups, the radius bound and
/// the lazy NURBS form are derived from it.
#[derive(Clone)]
pub struct SweepSurface {
    /// Homogeneous rows `w_j·P_j` (rows 0 and 2: `P_j`, weight 1).
    xs: [BsplineCurve; 3],
    /// The weight of the middle row, in `x` (`y` unused).
    w1: Bspline<DVec2>,
    period: f64,
    /// Parameters where the surface is only C0 (joints of pieces), in
    /// `[0, period)`, increasing.
    joints: Vec<f64>,
    /// Points on a grid of `(u, v)` (projection seeds).
    seeds: Vec<(DVec2, DVec3)>,
    /// Bounding spheres of runs of seeds (centre, radius, seed range), so
    /// that projection skips the runs that cannot hold the nearest seed.
    groups: Vec<(DVec3, f64, usize, usize)>,
    min_radius: f64,
    /// The same surface as a [`BsplineSurface`], made on first use (the
    /// intersections work on that form, docs/design/intersections.md).
    nurbs: Lazy<Arc<BsplineSurface>>,
    /// Its closed form, when it is an arc turned about an axis.
    revolved: Lazy<Revolved>,
}

impl PartialEq for SweepSurface {
    fn eq(&self, other: &Self) -> bool {
        self.period == other.period
            && self.joints == other.joints
            && self.w1 == other.w1
            && self.xs == other.xs
    }
}

impl std::fmt::Debug for SweepSurface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SweepSurface")
            .field("xs", &self.xs)
            .field("w1", &self.w1)
            .field("period", &self.period)
            .field("joints", &self.joints)
            .finish_non_exhaustive()
    }
}

/// A Newton step of this share of the parameter range is rounding.
const STILL: f64 = 1e-14;

/// Something worked out from the definition on first use (`None`: the
/// surface has none). A clone starts without it.
struct Lazy<T>(std::sync::OnceLock<Option<T>>);

impl<T> Default for Lazy<T> {
    fn default() -> Self {
        Lazy(std::sync::OnceLock::new())
    }
}

impl<T> Clone for Lazy<T> {
    fn clone(&self) -> Self {
        Lazy::default()
    }
}

/// Numerators and denominators with their derivatives: of the three rows
/// (index `[row][du]`), or of a point (index `[du][dv]`).
type Homogeneous = ([[DVec3; 3]; 3], [[f64; 3]; 3]);

/// The point at `v` between the `rows` of one `u`.
fn blend((x, w): &Homogeneous, v: f64) -> Homogeneous {
    let b = bernstein(v.clamp(0.0, 1.0));
    let mut n = [[DVec3::ZERO; 3]; 3];
    let mut d = [[0.0; 3]; 3];
    for du in 0..3 {
        for dv in 0..3 {
            for j in 0..3 {
                n[du][dv] += x[j][du] * b[dv][j];
                d[du][dv] += w[j][du] * b[dv][j];
            }
        }
    }
    (n, d)
}

/// `[∂S/∂u, ∂S/∂v]`.
fn first((n, d): &Homogeneous) -> [DVec3; 2] {
    let s = n[0][0] / d[0][0];
    [
        (n[1][0] - s * d[1][0]) / d[0][0],
        (n[0][1] - s * d[0][1]) / d[0][0],
    ]
}

/// `[∂²S/∂u², ∂²S/∂u∂v, ∂²S/∂v²]`.
fn second(h: &Homogeneous) -> [DVec3; 3] {
    let (n, d) = h;
    let w = d[0][0];
    let s = n[0][0] / w;
    let [su, sv] = first(h);
    let suu = (n[2][0] - su * (2.0 * d[1][0]) - s * d[2][0]) / w;
    let svv = (n[0][2] - sv * (2.0 * d[0][1]) - s * d[0][2]) / w;
    let suv = (n[1][1] - su * d[0][1] - sv * d[1][0] - s * d[1][1]) / w;
    [suu, suv, svv]
}

/// The smaller radius of normal curvature along `u` and `v`.
fn radius(h: &Homogeneous) -> f64 {
    let ([su, sv], [suu, _, svv]) = (first(h), second(h));
    let n = su.cross(sv).normalize_or_zero();
    let ku = suu.dot(n).abs() / su.length_squared().max(1e-300);
    let kv = svv.dot(n).abs() / sv.length_squared().max(1e-300);
    let k = ku.max(kv);
    if k > 0.0 {
        1.0 / k
    } else {
        f64::INFINITY
    }
}

/// Quadratic Bernstein polynomials and their first two derivatives.
fn bernstein(v: f64) -> [[f64; 3]; 3] {
    let s = 1.0 - v;
    [
        [s * s, 2.0 * v * s, v * v],
        [-2.0 * s, 2.0 - 4.0 * v, 2.0 * v],
        [2.0, -4.0, 2.0],
    ]
}

impl SweepSurface {
    /// The surface through closed sections: `params` has one entry more than
    /// `sections` (the last is where the surface returns to the first
    /// section); every section is `[start, middle control point, end]` with
    /// the middle weight in `weights` (1 for a segment: the middle point is
    /// then the midpoint).
    pub fn interpolate(
        params: &[f64],
        sections: &[[DVec3; 3]],
        weights: &[f64],
    ) -> Result<SweepSurface, BsplineError> {
        if sections.len() != weights.len() || weights.iter().any(|w| !w.is_finite() || *w <= 0.0) {
            return Err(BsplineError::BadParameter);
        }
        let row = |j: usize| -> Vec<DVec3> {
            sections
                .iter()
                .zip(weights)
                .map(|(s, &w)| if j == 1 { s[1] * w } else { s[j] })
                .collect()
        };
        let x0 = Bspline::interpolate_at(&row(0), params, 3, true)?;
        let x1 = Bspline::interpolate_at(&row(1), params, 3, true)?;
        let x2 = Bspline::interpolate_at(&row(2), params, 3, true)?;
        let ws: Vec<DVec2> = weights.iter().map(|&w| DVec2::new(w, 0.0)).collect();
        let w1 = Bspline::interpolate_at(&ws, params, 3, true)?;
        let period = params[params.len() - 1] - params[0];
        if params[0] != 0.0 {
            return Err(BsplineError::BadParameter);
        }
        let mut s = SweepSurface {
            xs: [x0, x1, x2],
            w1,
            period,
            joints: Vec::new(),
            seeds: Vec::new(),
            groups: Vec::new(),
            min_radius: f64::INFINITY,
            nurbs: Lazy::default(),
            revolved: Lazy::default(),
        };
        s.finish();
        Ok(s)
    }

    /// [`SweepSurface::interpolate`] in pieces joined with only positional
    /// continuity: `joints` (strictly increasing, the first `0`) are indices
    /// into `params` where the surface may turn (a C0 knot of multiplicity
    /// 3); between two joints (and from the last to the end of the period)
    /// the rows are clamped cubic interpolants of the sections there, both
    /// joint sections included. Every piece needs at least four sections.
    pub fn interpolate_pieces(
        params: &[f64],
        sections: &[[DVec3; 3]],
        weights: &[f64],
        joints: &[usize],
    ) -> Result<SweepSurface, BsplineError> {
        let m = sections.len();
        if weights.len() != m
            || params.len() != m + 1
            || params[0] != 0.0
            || weights.iter().any(|w| !w.is_finite() || *w <= 0.0)
            || joints.first() != Some(&0)
            || joints.windows(2).any(|w| w[1] < w[0] + 3)
            || joints.last().is_some_and(|&j| j + 3 > m)
        {
            return Err(BsplineError::BadParameter);
        }
        let row = |j: usize, i: usize| -> DVec3 {
            let (s, w) = (sections[i % m], weights[i % m]);
            if j == 1 {
                s[1] * w
            } else {
                s[j]
            }
        };
        let mut xs = Vec::new();
        for j in 0..3 {
            let mut pieces = Vec::new();
            for (k, &a) in joints.iter().enumerate() {
                let b = joints.get(k + 1).copied().unwrap_or(m);
                let pts: Vec<DVec3> = (a..=b).map(|i| row(j, i)).collect();
                pieces.push(Bspline::interpolate_at(&pts, &params[a..=b], 3, false)?);
            }
            xs.push(join_periodic(&pieces)?);
        }
        let mut wp = Vec::new();
        for (k, &a) in joints.iter().enumerate() {
            let b = joints.get(k + 1).copied().unwrap_or(m);
            let pts: Vec<DVec2> = (a..=b).map(|i| DVec2::new(weights[i % m], 0.0)).collect();
            wp.push(Bspline::interpolate_at(&pts, &params[a..=b], 3, false)?);
        }
        let w1 = join_periodic(&wp)?;
        if w1.points().iter().any(|p| p.x <= 0.0) {
            return Err(BsplineError::BadParameter);
        }
        let [x0, x1, x2]: [BsplineCurve; 3] =
            xs.try_into().map_err(|_| BsplineError::BadParameter)?;
        let mut s = SweepSurface {
            xs: [x0, x1, x2],
            w1,
            period: params[m],
            joints: joints.iter().map(|&j| params[j]).collect(),
            seeds: Vec::new(),
            groups: Vec::new(),
            min_radius: f64::INFINITY,
            nurbs: Lazy::default(),
            revolved: Lazy::default(),
        };
        s.finish();
        Ok(s)
    }

    /// What defines the surface: its three rows, the weight of the middle
    /// one, the period and the joints.
    pub(crate) fn definition(&self) -> (&[BsplineCurve; 3], &Bspline<DVec2>, f64, &[f64]) {
        (&self.xs, &self.w1, self.period, &self.joints)
    }

    /// The surface of a [`Self::definition`]; `None` when it is not one.
    pub(crate) fn from_definition(
        xs: [BsplineCurve; 3],
        w1: Bspline<DVec2>,
        period: f64,
        joints: Vec<f64>,
    ) -> Option<SweepSurface> {
        let domain = [0.0, period];
        let near = |d: [f64; 2]| {
            d.iter()
                .zip(domain)
                .all(|(a, b)| (a - b).abs() <= 1e-9 * period)
        };
        let valid = period > 0.0
            && xs.iter().all(|x| near(x.domain()))
            && near(w1.domain())
            && w1.points().iter().all(|p| p.x > 0.0)
            && joints.windows(2).all(|w| w[0] < w[1])
            && joints.iter().all(|j| (0.0..period).contains(j));
        if !valid {
            return None;
        }
        let mut s = SweepSurface {
            xs,
            w1,
            period,
            joints,
            seeds: Vec::new(),
            groups: Vec::new(),
            min_radius: f64::INFINITY,
            nurbs: Lazy::default(),
            revolved: Lazy::default(),
        };
        s.finish();
        Some(s)
    }

    /// Seeds and the smallest radius of curvature.
    fn finish(&mut self) {
        let br = self.xs[0].breaks();
        let mut us = Vec::new();
        for w in br.windows(2) {
            for k in 0..4 {
                us.push(w[0] + (w[1] - w[0]) * k as f64 / 4.0);
            }
        }
        // The rows are worked out once for all places of a column.
        let columns = crate::parallel::map_if(us.len() > 128, us.len(), |i| {
            let rows = self.rows(us[i]);
            let mut least = f64::INFINITY;
            let column: [(DVec2, DVec3); 9] = std::array::from_fn(|k| {
                let v = k as f64 / 8.0;
                let h = blend(&rows, v);
                if k % 4 == 0 {
                    least = least.min(radius(&h));
                }
                (DVec2::new(us[i], v), h.0[0][0] / h.1[0][0])
            });
            (column, least)
        });
        let mut seeds = Vec::with_capacity(us.len() * 9);
        let mut min_r = f64::INFINITY;
        for (column, least) in columns {
            seeds.extend(column);
            min_r = min_r.min(least);
        }
        // One group per span between breaks (four columns of nine seeds).
        self.groups = seeds
            .chunks(36)
            .enumerate()
            .map(|(k, c)| {
                let centre = c.iter().map(|x| x.1).sum::<DVec3>() / c.len() as f64;
                let radius = c.iter().map(|x| x.1.distance(centre)).fold(0.0, f64::max);
                (centre, radius, 36 * k, 36 * k + c.len())
            })
            .collect();
        self.seeds = seeds;
        self.min_radius = min_r.max(10.0 * tol::LINEAR);
    }

    /// The period of `u`.
    pub fn period(&self) -> f64 {
        self.period
    }

    /// The parameters where the surface is only C0 (joints of pieces), in
    /// `[0, period)`, increasing; empty for a surface smooth all round.
    pub fn joints(&self) -> &[f64] {
        &self.joints
    }

    /// A lower bound of the radii of curvature (sampled).
    pub fn min_radius(&self) -> f64 {
        self.min_radius
    }

    /// Feeds the definition (the rows, the middle weight, the period and
    /// the joints; not the derived seeds) to `h`, for cache keys.
    pub(crate) fn hash_definition(&self, h: &mut impl std::hash::Hasher) {
        // Each list ends with its length, so lists cannot run into each other.
        let mut bits = |xs: &mut dyn Iterator<Item = f64>| {
            let mut n = 0usize;
            for x in xs {
                h.write_u64(x.to_bits());
                n += 1;
            }
            h.write_usize(n);
        };
        for row in &self.xs {
            bits(&mut row.knots().iter().copied());
            bits(&mut row.points().iter().flat_map(|p| p.to_array()));
            bits(&mut row.weights().unwrap_or(&[]).iter().copied());
        }
        bits(&mut self.w1.knots().iter().copied());
        bits(&mut self.w1.points().iter().flat_map(|p| p.to_array()));
        bits(&mut self.w1.weights().unwrap_or(&[]).iter().copied());
        bits(&mut std::iter::once(self.period));
        bits(&mut self.joints.iter().copied());
    }

    /// Row `0` (`v = 0`) or `2` (`v = 1`) as a curve: `row(j).eval(u) =
    /// eval(u, v_j)`.
    pub fn row(&self, j: usize) -> BsplineCurve {
        self.xs[j.min(2)].clone()
    }

    /// Distance from `p` to row `j` over `[u0, u1]`.
    pub fn row_distance(&self, j: usize, p: DVec3, u0: f64, u1: f64) -> f64 {
        let row = &self.xs[j.min(2)];
        let t = row.closest_in(p, u0, u1);
        row.eval(t).distance(p)
    }

    /// The knots of the rows in `[t0, t1]` with both ends (the pieces on
    /// which the surface is one rational polynomial in `u`).
    pub fn breaks_in(&self, t0: f64, t1: f64) -> Vec<f64> {
        self.xs[0].breaks_in(t0, t1)
    }

    /// Numerator and denominator with their `u` derivatives (orders 0..=2)
    /// for the three rows.
    fn rows(&self, u: f64) -> Homogeneous {
        let x = [self.xs[0].ders(u), self.xs[1].ders(u), self.xs[2].ders(u)];
        let w1 = self.w1.ders(u);
        let w = [
            [1.0, 0.0, 0.0],
            [w1[0].x, w1[1].x, w1[2].x],
            [1.0, 0.0, 0.0],
        ];
        (x, w)
    }

    /// `N`, `D` and their partial derivatives: index `[du][dv]`.
    fn hom(&self, uv: DVec2) -> Homogeneous {
        blend(&self.rows(uv.x), uv.y)
    }

    pub fn eval(&self, uv: DVec2) -> DVec3 {
        let v = uv.y.clamp(0.0, 1.0);
        let b = [(1.0 - v) * (1.0 - v), 2.0 * v * (1.0 - v), v * v];
        let [x0, x1, x2] = [0, 1, 2].map(|j| self.xs[j].eval(uv.x));
        let w1 = self.w1.eval(uv.x).x;
        (x0 * b[0] + x1 * b[1] + x2 * b[2]) / (b[0] + w1 * b[1] + b[2])
    }

    /// The denominator `Σ b_j(v)·W_j(u)` of the surface at `uv`.
    pub fn denominator(&self, uv: DVec2) -> f64 {
        self.hom(uv).1[0][0]
    }

    /// `[∂S/∂u, ∂S/∂v]`.
    pub fn d1(&self, uv: DVec2) -> [DVec3; 2] {
        first(&self.hom(uv))
    }

    /// `[∂²S/∂u², ∂²S/∂u∂v, ∂²S/∂v²]`.
    pub fn d2(&self, uv: DVec2) -> [DVec3; 3] {
        second(&self.hom(uv))
    }

    /// `∂S/∂u × ∂S/∂v` normalised.
    pub fn normal(&self, uv: DVec2) -> DVec3 {
        let [su, sv] = self.d1(uv);
        su.cross(sv).normalize_or_zero()
    }

    /// The projection seeds ([`crate::surface::Surface::samples`]).
    pub fn samples(&self) -> &[(DVec2, DVec3)] {
        &self.seeds
    }

    /// The first seed nearest to `p` (the same as scanning every seed):
    /// groups whose bounding sphere lies farther than a seed already known
    /// are skipped.
    fn nearest_seed(&self, p: DVec3) -> (f64, DVec2) {
        let lower = |g: &(DVec3, f64, usize, usize)| {
            let d = (g.0.distance(p) - g.1).max(0.0);
            d * d
        };
        // A bound from the group with the nearest centre.
        let mut bound = f64::INFINITY;
        if let Some(g) = self
            .groups
            .iter()
            .min_by(|a, b| a.0.distance_squared(p).total_cmp(&b.0.distance_squared(p)))
        {
            for &(_, q) in &self.seeds[g.2..g.3] {
                bound = bound.min(q.distance_squared(p));
            }
        }
        let mut best = (f64::INFINITY, DVec2::ZERO);
        for g in &self.groups {
            if lower(g) > bound.min(best.0) {
                continue;
            }
            for &(uv, q) in &self.seeds[g.2..g.3] {
                let d = q.distance_squared(p);
                if d < best.0 {
                    best = (d, uv);
                }
            }
        }
        best
    }

    /// Parameters of the closest point (`u` in `[0, period)`, `v` in
    /// `[0, 1]`): the nearest seed, then Newton's iteration on the squared
    /// distance (Gauss–Newton where the Hessian is not positive). Across a
    /// joint the surface turns, so the iteration stays between joints and,
    /// when it stops on one, is repeated on the other side.
    pub fn project(&self, p: DVec3) -> DVec2 {
        let best = self.nearest_seed(p);
        let uv = if self.joints.is_empty() {
            self.newton(p, best.1, f64::NEG_INFINITY, f64::INFINITY)
        } else {
            let (lo, hi) = self.between_joints(best.1.x);
            let mut uv = self.newton(p, best.1, lo, hi);
            let eps = 1e-12 * self.period.max(1.0);
            for (at, other) in [(lo, -1.0), (hi, 1.0)] {
                if (uv.x - at).abs() <= eps {
                    let (l2, h2) = self.between_joints(at + other * 2.0 * eps);
                    let (l2, h2) = if other < 0.0 && h2 < at - eps {
                        (l2 + self.period, h2 + self.period)
                    } else if other > 0.0 && l2 > at + eps {
                        (l2 - self.period, h2 - self.period)
                    } else {
                        (l2, h2)
                    };
                    let alt = self.newton(p, DVec2::new(at, uv.y), l2, h2);
                    if self.eval(alt).distance_squared(p) < self.eval(uv).distance_squared(p) {
                        uv = alt;
                    }
                }
            }
            uv
        };
        DVec2::new(uv.x.rem_euclid(self.period).min(self.period), uv.y)
            .min(DVec2::new(self.period, 1.0))
            .max(DVec2::ZERO)
    }

    /// The joints around `u` (`lo ≤ u ≤ hi`, unwrapped around `u`).
    fn between_joints(&self, u: f64) -> (f64, f64) {
        let t = self.period;
        let w = u.rem_euclid(t);
        let base = u - w;
        let j = &self.joints;
        match j.iter().rposition(|&x| x <= w) {
            Some(i) => {
                let hi = if i + 1 < j.len() { j[i + 1] } else { j[0] + t };
                (base + j[i], base + hi)
            }
            None => (base + j[j.len() - 1] - t, base + j[0]),
        }
    }

    /// Newton's iteration from `uv` with `u` kept in `[lo, hi]`.
    fn newton(&self, p: DVec3, mut uv: DVec2, lo: f64, hi: f64) -> DVec2 {
        for _ in 0..40 {
            let r = self.eval(uv) - p;
            let [su, sv] = self.d1(uv);
            let [suu, suv, svv] = self.d2(uv);
            let g = DVec2::new(su.dot(r), sv.dot(r));
            let (mut a, b, mut c) = (su.dot(su), su.dot(sv), sv.dot(sv));
            let (a2, b2, c2) = (a + suu.dot(r), b + suv.dot(r), c + svv.dot(r));
            let (h11, h12, h22) = if a2 > 0.0 && a2 * c2 - b2 * b2 > 0.0 {
                (a2, b2, c2)
            } else {
                (a, b, c)
            };
            let at_edge = (uv.y <= 0.0 && g.y > 0.0) || (uv.y >= 1.0 && g.y < 0.0);
            let step = if at_edge {
                // On the boundary row: a one-dimensional step in `u`.
                a = h11.max(1e-300);
                c = 1.0;
                DVec2::new(-g.x / a, 0.0 * c)
            } else {
                let det = h11 * h22 - h12 * h12;
                if det.abs() <= 1e-300 {
                    break;
                }
                DVec2::new(
                    -(h22 * g.x - h12 * g.y) / det,
                    -(h11 * g.y - h12 * g.x) / det,
                )
            };
            let next = DVec2::new(
                (uv.x + step.x).clamp(lo, hi),
                (uv.y + step.y).clamp(0.0, 1.0),
            );
            let moved = (next - uv).abs();
            uv = next;
            // Rounding keeps the last steps near 1e-15: asking for less than
            // this ran the iteration to its limit at most points.
            if moved.x <= STILL * self.period.max(1.0) && moved.y <= STILL {
                break;
            }
        }
        uv
    }

    /// The surface with every control point mapped by the affine map `f`;
    /// `flip` swaps the boundary rows (`v ↦ 1 − v`), which keeps the normal
    /// on the mapped side under a mirror.
    pub fn map(&self, f: impl Fn(DVec3) -> DVec3, flip: bool) -> SweepSurface {
        let mut s = self.mapped(f, flip);
        s.finish();
        s
    }

    /// The surface moved by `t`: what is worked out when it is made moves
    /// along with it, except under a mirror.
    pub fn transformed(&self, t: &crate::transform::Transform) -> SweepSurface {
        if t.is_mirror() {
            return self.map(|p| t.point(p), true);
        }
        let groups = self.groups.iter();
        SweepSurface {
            seeds: self.seeds.iter().map(|&(uv, p)| (uv, t.point(p))).collect(),
            groups: groups.map(|g| (t.point(g.0), g.1, g.2, g.3)).collect(),
            min_radius: self.min_radius,
            ..self.mapped(|p| t.point(p), false)
        }
    }

    /// [`Self::map`] without the seeds and what comes with them.
    fn mapped(&self, f: impl Fn(DVec3) -> DVec3, flip: bool) -> SweepSurface {
        let w: Vec<f64> = self.w1.points().iter().map(|p| p.x).collect();
        let x1 = self.xs[1].map_points_indexed(|i, x| f(x / w[i]) * w[i]);
        SweepSurface {
            xs: if flip {
                [self.xs[2].map_points(&f), x1, self.xs[0].map_points(&f)]
            } else {
                [self.xs[0].map_points(&f), x1, self.xs[2].map_points(&f)]
            },
            w1: self.w1.clone(),
            period: self.period,
            joints: self.joints.clone(),
            seeds: Vec::new(),
            groups: Vec::new(),
            min_radius: f64::INFINITY,
            nurbs: Lazy::default(),
            revolved: Lazy::default(),
        }
    }

    /// The same surface as a rational tensor-product B-spline surface with
    /// the same parameters (periodic cubic in `u` over `[0, period)`, a
    /// quadratic Bezier in `v` over `[0, 1]`): the control rows are the
    /// rows of the sweep, the middle one divided by its weights. Exact, not
    /// fitted. Made once and kept. `None` when the rows do not share one
    /// knot vector (never for the sweeps the fillets make).
    pub fn to_bspline(&self) -> Option<Arc<BsplineSurface>> {
        self.nurbs.0.get_or_init(|| self.make_bspline()).clone()
    }

    fn make_bspline(&self) -> Option<Arc<BsplineSurface>> {
        let knots = self.xs[0].knots();
        if self
            .xs
            .iter()
            .any(|x| x.knots() != knots || x.degree() != 3 || x.is_rational())
            || self.w1.knots() != knots
            || !self.xs[0].is_periodic()
        {
            return None;
        }
        let n = self.xs[0].points().len();
        let w: Vec<f64> = self.w1.points().iter().map(|p| p.x).collect();
        let mut points = Vec::with_capacity(3 * n);
        let mut weights = Vec::with_capacity(3 * n);
        for (i, &wi) in w.iter().enumerate() {
            points.push(self.xs[0].points()[i]);
            points.push(self.xs[1].points()[i] / wi);
            points.push(self.xs[2].points()[i]);
            weights.extend([1.0, wi, 1.0]);
        }
        BsplineSurface::new_periodic(
            [3, 2],
            [knots.to_vec(), vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0]],
            [n, 3],
            points,
            Some(weights),
            [true, false],
        )
        .ok()
        .map(Arc::new)
    }

    /// The closed form of the surface when it is an arc turned about an axis
    /// ([`crate::revolved_sweep`]). Looked for once and kept.
    pub fn revolved(&self) -> Option<&Revolved> {
        self.revolved.0.get_or_init(|| Revolved::of(self)).as_ref()
    }

    /// The control points `[start, middle, end]` of the section at `u`.
    pub(crate) fn section(&self, u: f64) -> [DVec3; 3] {
        let (x, w) = self.rows(u);
        [x[0][0], x[1][0] / w[1][0], x[2][0]]
    }

    /// Every section scaled by `k` about the point `Σ share_j·P_j` of its
    /// control points (`Σ share_j = 1`), with the same parameters and
    /// weights.
    pub(crate) fn scaled_sections(&self, share: [f64; 3], k: f64) -> SweepSurface {
        let w: Vec<f64> = self.w1.points().iter().map(|p| p.x).collect();
        let at = |j: usize, i: usize| {
            let p = self.xs[j].points()[i];
            if j == 1 {
                p / w[i]
            } else {
                p
            }
        };
        let row = |j: usize| {
            self.xs[j].map_points_indexed(|i, _| {
                let c: DVec3 = (0..3).map(|l| at(l, i) * share[l]).sum();
                let p = c + (at(j, i) - c) * k;
                if j == 1 {
                    p * w[i]
                } else {
                    p
                }
            })
        };
        let mut s = SweepSurface {
            xs: [row(0), row(1), row(2)],
            w1: self.w1.clone(),
            period: self.period,
            joints: self.joints.clone(),
            seeds: Vec::new(),
            groups: Vec::new(),
            min_radius: f64::INFINITY,
            nurbs: Lazy::default(),
            revolved: Lazy::default(),
        };
        s.finish();
        s
    }

    /// Finite control points, positive weights.
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(self.period.is_finite() && self.period > 0.0) {
            return Err("swept surface period is not positive");
        }
        if self
            .xs
            .iter()
            .any(|x| x.points().iter().any(|p| !p.is_finite()))
        {
            return Err("swept surface control point is not finite");
        }
        if self
            .w1
            .points()
            .iter()
            .any(|p| !p.x.is_finite() || p.x <= 0.0)
        {
            return Err("swept surface weight is not positive");
        }
        Ok(())
    }
}

/// Clamped cubic pieces, each starting where the previous one ends (the
/// last ending where the first starts, one period on), joined into one
/// periodic curve with a triple knot at every joint.
fn join_periodic<P: crate::bspline::Vector>(
    pieces: &[Bspline<P>],
) -> Result<Bspline<P>, BsplineError> {
    let mut pts = Vec::new();
    let mut knots = Vec::new();
    for b in pieces {
        let (kn, ps) = (b.knots(), b.points());
        let n = ps.len();
        if b.degree() != 3 || n < 4 || b.is_rational() {
            return Err(BsplineError::BadParameter);
        }
        pts.extend_from_slice(&ps[..n - 1]);
        knots.extend([kn[0]; 3]);
        knots.extend_from_slice(&kn[4..n]);
    }
    let last = pieces.last().ok_or(BsplineError::BadParameter)?;
    knots.push(last.knots()[last.knots().len() - 1]);
    // The joint point of the knot triple at period index `s` is control
    // point `s + 2`.
    pts.rotate_right(2);
    Bspline::periodic(3, &knots, pts, None)
}

/// Parameters along a 3D B-spline curve over `[t0, t1]`: its knots and
/// steps of at most one segment angle of tangent turn between them.
pub fn sample_params(curve: &BsplineCurve, t0: f64, t1: f64, segments: usize) -> Vec<f64> {
    let step = TAU / segments.max(3) as f64;
    let br = curve.breaks_in(t0, t1);
    let mut out = vec![t0];
    for w in br.windows(2) {
        let (a, b) = (w[0], w[1]);
        let mut turn = 0.0;
        let k = 8;
        let mut prev = curve.d1(a + (b - a) * 1e-9);
        for i in 1..=k {
            let t = if i == k {
                b - (b - a) * 1e-9
            } else {
                a + (b - a) * (i as f64 / k as f64)
            };
            let d = curve.d1(t);
            let ang = prev.cross(d).length().atan2(prev.dot(d));
            if ang.is_finite() {
                turn += ang;
            }
            prev = d;
        }
        let n = ((turn / step).ceil() as usize).max(1);
        for i in 1..n {
            out.push(a + (b - a) * (i as f64 / n as f64));
        }
        out.push(b);
    }
    let last = out.len() - 1;
    out[last] = t1;
    out
}

/// The smallest radius of curvature of a 3D B-spline curve (sampled).
pub fn min_radius(curve: &BsplineCurve) -> f64 {
    let [a, b] = curve.domain();
    curve.radius_or(|| min_radius_in(curve, a, b))
}

/// The smallest radius of curvature of a 3D B-spline curve over `[t0, t1]`
/// (sampled as [`min_radius`] samples the whole curve). A query on a short
/// piece of a long curve (an iso-curve of a surface with some 2000 rows)
/// pays for that piece only.
pub fn min_radius_in(curve: &BsplineCurve, t0: f64, t1: f64) -> f64 {
    sample_params(curve, t0, t1, 64)
        .windows(2)
        .flat_map(|w| [w[0], 0.5 * (w[0] + w[1])])
        .map(|t| {
            let [_, d1, d2] = curve.ders(t);
            let k = d1.cross(d2).length();
            if k <= 0.0 {
                f64::INFINITY
            } else {
                d1.length().powi(3) / k
            }
        })
        .fold(f64::INFINITY, f64::min)
        .max(10.0 * tol::LINEAR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    /// The radius of curvature over a piece of a curve is that piece's: a
    /// straight run far from a tight bend is not charged with the bend (the
    /// sampling of intersections on a piece of a long iso-curve follows the
    /// piece), and over the whole domain it is the curve's.
    #[test]
    fn the_radius_of_curvature_of_a_piece_is_the_pieces() {
        // A run along x, a bend of radius about 1 near x = 10, then up.
        let pts: Vec<DVec3> = (0..40)
            .map(|k| {
                let x = k as f64;
                if x <= 10.0 {
                    DVec3::new(x, 0.0, 0.0)
                } else {
                    DVec3::new(10.0, x - 10.0, 0.0)
                }
            })
            .collect();
        let knots: Vec<f64> = [0.0; 3]
            .into_iter()
            .chain((1..38).map(|k| k as f64))
            .chain([38.0; 3])
            .collect();
        let c = BsplineCurve::new(2, knots, pts, None).unwrap();
        let [a, b] = c.domain();
        assert_eq!(min_radius_in(&c, a, b), min_radius(&c));
        let bend = min_radius(&c);
        assert!(bend < 2.0, "{bend}");
        // The straight run before the bend, and a piece around the bend.
        assert!(min_radius_in(&c, 0.0, 5.0) > 1e3 * bend);
        assert!(min_radius_in(&c, 8.0, 12.0) < 2.0);
    }

    /// A torus quarter tube swept around Z: sections are quarter circles.
    fn quarter_tube(n: usize) -> SweepSurface {
        let (big, r) = (10.0, 2.0);
        let mut params = Vec::new();
        let mut secs = Vec::new();
        let mut ws = Vec::new();
        for k in 0..n {
            let a = TAU * k as f64 / n as f64;
            let e = DVec3::new(a.cos(), a.sin(), 0.0);
            let c = e * big;
            secs.push([c + e * r, c + (e + DVec3::Z) * r, c + DVec3::Z * r]);
            ws.push((FRAC_PI_2 / 2.0).cos());
            params.push(big * a);
        }
        params.push(big * TAU);
        SweepSurface::interpolate(&params, &secs, &ws).unwrap()
    }

    #[test]
    fn sections_are_exact_and_rows_close_to_the_torus() {
        let s = quarter_tube(256);
        let torus = |p: DVec3| {
            let rho = p.x.hypot(p.y);
            ((rho - 10.0).hypot(p.z) - 2.0).abs()
        };
        for k in 0..400 {
            for j in 0..=10 {
                let uv = DVec2::new(s.period() * k as f64 / 400.0, j as f64 / 10.0);
                assert!(torus(s.eval(uv)) < 1e-7, "{uv}");
            }
        }
        // Derivatives against differences.
        let uv = DVec2::new(3.3, 0.4);
        let h = 1e-5;
        let [su, sv] = s.d1(uv);
        let du = (s.eval(uv + DVec2::X * h) - s.eval(uv - DVec2::X * h)) / (2.0 * h);
        let dv = (s.eval(uv + DVec2::Y * h) - s.eval(uv - DVec2::Y * h)) / (2.0 * h);
        assert!(su.distance(du) < 1e-6 && sv.distance(dv) < 1e-6);
        let [suu, suv, svv] = s.d2(uv);
        let [a, b] = s.d1(uv + DVec2::X * h);
        let [c, d] = s.d1(uv - DVec2::X * h);
        assert!(suu.distance((a - c) / (2.0 * h)) < 1e-5);
        assert!(suv.distance((b - d) / (2.0 * h)) < 1e-5);
        let [_, e] = s.d1(uv + DVec2::Y * h);
        let [_, f] = s.d1(uv - DVec2::Y * h);
        assert!(svv.distance((e - f) / (2.0 * h)) < 1e-5);
    }

    #[test]
    fn projection_inverts_evaluation() {
        let s = quarter_tube(64);
        for k in 0..97 {
            for j in 0..=6 {
                let uv = DVec2::new(s.period() * k as f64 / 97.0, j as f64 / 6.0);
                let p = s.eval(uv);
                let q = s.project(p);
                assert!(s.eval(q).distance(p) < 1e-10, "{uv} -> {q}");
                // Off the surface along the normal (inside the tube's reach).
                let off = p + s.normal(uv) * 0.5;
                let q = s.project(off);
                assert!((s.eval(q).distance(off) - 0.5).abs() < 1e-9 || j == 0 || j == 6);
            }
        }
    }

    #[test]
    fn affine_map_moves_the_surface() {
        let s = quarter_tube(32);
        let m = s.map(|p| DVec3::new(p.x + 1.0, -p.y, 2.0 * p.z), false);
        for k in 0..20 {
            let uv = DVec2::new(s.period() * k as f64 / 20.0, 0.37);
            let p = s.eval(uv);
            let q = m.eval(uv);
            assert!(q.distance(DVec3::new(p.x + 1.0, -p.y, 2.0 * p.z)) < 1e-12);
        }
    }

    /// A quarter circle (in the plane of X and Z) translated along the
    /// boundary of a square: four flat pieces joined only in position.
    #[test]
    fn pieces_meet_at_sharp_joints() {
        let corners = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::new(10.0, 10.0, 0.0),
            DVec3::new(0.0, 10.0, 0.0),
        ];
        let path = |u: f64| {
            let k = ((u / 10.0).floor() as usize).min(3);
            corners[k].lerp(corners[(k + 1) % 4], u / 10.0 - k as f64)
        };
        let w = (FRAC_PI_2 / 2.0).cos();
        let (mut params, mut secs, mut ws, mut joints) = (vec![], vec![], vec![], vec![]);
        for k in 0..4 {
            joints.push(secs.len());
            for j in 0..6 {
                let u = 10.0 * k as f64 + 10.0 * j as f64 / 6.0;
                let c = path(u);
                secs.push([c + DVec3::X, c + DVec3::X + DVec3::Z, c + DVec3::Z]);
                ws.push(w);
                params.push(u);
            }
        }
        params.push(40.0);
        let s = SweepSurface::interpolate_pieces(&params, &secs, &ws, &joints).unwrap();
        assert_eq!(s.period(), 40.0);
        // Straight pieces are reproduced exactly (no overshoot at the
        // joints).
        let mid = (DVec3::X + DVec3::Z) / 2f64.sqrt();
        for k in 0..400 {
            let u = 40.0 * k as f64 / 400.0;
            assert!(s.eval(DVec2::new(u, 0.0)).distance(path(u) + DVec3::X) < 1e-12);
            assert!(
                s.eval(DVec2::new(u, 0.5)).distance(path(u) + mid) < 1e-12,
                "{u}"
            );
        }
    }

    /// The exact NURBS form the intersections use (booleans.md §15) is
    /// the same surface, point for point, for smooth and jointed sweeps;
    /// a line through the tube meets it where it meets the torus.
    #[test]
    fn the_nurbs_form_is_the_same_surface() {
        let s = quarter_tube(48);
        let b = s.to_bspline().unwrap();
        for k in 0..60 {
            for j in 0..=8 {
                let uv = DVec2::new(s.period() * k as f64 / 60.0, j as f64 / 8.0);
                assert!(b.eval(uv).distance(s.eval(uv)) < 1e-9, "{uv}");
            }
        }
        // Cached: the same form twice.
        assert!(Arc::ptr_eq(&b, &s.to_bspline().unwrap()));
        let line = crate::curve::Curve::Line(crate::curve::Line {
            origin: DVec3::new(11.0, 0.0, 10.0),
            dir: DVec3::new(0.0, 0.0, -1.0),
        });
        let surface = crate::surface::Surface::Sweep(Arc::new(s));
        let hits = crate::intersect::curve_surface(&line, &surface)
            .unwrap()
            .hits;
        // The tube (centre radius 10, tube radius 2, upper outer quarter)
        // at x = 11: z = √3.
        assert!(
            hits.iter().any(|h| (h.point.z - 3f64.sqrt()).abs() < 1e-7),
            "{hits:?}"
        );
    }

    /// The largest distance between a fitted offset and the exact offset
    /// of `s` by `d`, on a grid finer than the row pieces (four points per
    /// piece) and across (sixteen).
    fn offset_error(s: &SweepSurface, fit: &BsplineSurface, d: f64) -> f64 {
        let br = s.breaks_in(0.0, s.period());
        let mut worst: f64 = 0.0;
        for w in br.windows(2) {
            for k in 0..4 {
                let u = w[0] + (w[1] - w[0]) * k as f64 / 4.0;
                for j in 0..=16 {
                    let uv = DVec2::new(u, j as f64 / 16.0);
                    let exact = s.eval(uv) + s.normal(uv) * d;
                    worst = worst.max(fit.eval(uv).distance(exact));
                }
            }
        }
        worst
    }

    /// The offset of a swept fillet follows the sweep's own parameterisation
    /// (surface-fitting.md §5): rational with the sweep's denominator and one
    /// quadratic span across (the offset of an arc section is the concentric
    /// arc), about two rows per row piece along (C1: the normal loses a
    /// derivative); within `OFFSET_TOLERANCE` of the exact offset between the
    /// samples too.
    #[test]
    fn the_offset_of_a_sweep_follows_its_parameterisation() {
        use crate::bspline::{offset_sweep, OFFSET_TOLERANCE};
        let tube = quarter_tube(200);
        let pieces = tube.breaks_in(0.0, tube.period()).len() - 1;
        for d in [0.5, -0.5] {
            let fit = offset_sweep(&tube, d).unwrap().surface;
            assert!(fit.is_rational());
            // A few pieces refined, where the interpolated sections are
            // farthest from the tube.
            let [rows, columns] = fit.count();
            assert!(
                columns == 3 && rows < 2 * pieces + pieces / 10,
                "{rows} x {columns}"
            );
            let e = offset_error(&tube, &fit, d);
            assert!(e <= OFFSET_TOLERANCE, "d = {d}: {e:e}");
            // At the sampled sections the sweep is the tube: the offset
            // lies on the tube of radius 2 ± 0.5.
            for k in 0..200 {
                let a = TAU * k as f64 / 200.0;
                let c = DVec3::new(a.cos(), a.sin(), 0.0) * 10.0;
                for j in 0..=8 {
                    let p = fit.eval(DVec2::new(10.0 * a, j as f64 / 8.0));
                    let r = p.distance(c);
                    assert!((r - 2.5).abs() < 1e-7 || (r - 1.5).abs() < 1e-7, "{r}");
                }
            }
        }
    }

    /// An infinite section weight is refused, as one that is not positive.
    #[test]
    fn infinite_section_weight_is_refused() {
        let (big, r, n) = (10.0, 2.0, 16);
        let mut params = Vec::new();
        let mut secs = Vec::new();
        for k in 0..n {
            let a = TAU * k as f64 / n as f64;
            let e = DVec3::new(a.cos(), a.sin(), 0.0);
            let c = e * big;
            secs.push([c + e * r, c + (e + DVec3::Z) * r, c + DVec3::Z * r]);
            params.push(big * a);
        }
        params.push(big * TAU);
        let mut ws = vec![(FRAC_PI_2 / 2.0).cos(); n];
        assert!(SweepSurface::interpolate(&params, &secs, &ws).is_ok());
        ws[3] = f64::INFINITY;
        assert_eq!(
            SweepSurface::interpolate(&params, &secs, &ws).err(),
            Some(BsplineError::BadParameter)
        );
    }
}
