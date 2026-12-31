// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fitted offset of a free-form surface (docs/design/surface-fitting.md
//! §5): `O(u, v) = S(u, v) + d·N(u, v)` sampled on a grid and fitted by a
//! B-spline surface within [`OFFSET_TOLERANCE`], same parameters as `S`.
//!
//! - **Space.** The fit starts from the surface's own spline space, its
//!   degree raised to at least [`OFFSET_DEGREE`] and every inner knot one
//!   multiplicity more (the offset of a `C^k` surface is only `C^(k−1)`: `N` loses one
//!   derivative), then halves the spans where the check points are off.
//! - **Rational surfaces** are fitted in homogeneous coordinates with the
//!   surface's own denominator: an offset that is itself an exact NURBS of
//!   the space (the offset row of a rational arc swept rigidly, a section
//!   circle) is reproduced exactly.
//! - **Extension.** A direction the surface extends past its domain
//!   (`BsplineSurface::extension`) is fitted over the extended domain, so
//!   the offset face can grow to meet offset neighbours (a shell wall
//!   meeting a removed face moved outwards). The fitted surface keeps the
//!   parameters of the original over the old domain.
//! - **Curvature.** Where `1 − d·κ` comes within [`CURVATURE_MARGIN`] of 0
//!   for a principal curvature `κ` (signed against the normal), the offset
//!   folds: refused with the radius `1/|κ|` there.
//!
//! The tolerance is far below the kernel's `LINEAR`: an offset face meets
//! the exact offsets of its neighbours (planes, cylinders, other fitted
//! faces) within the modelling tolerance, so the solid offset needs no
//! per-edge tolerance.

use super::fit_surf::{FitTarget, FittedSurface};
use super::space::KnotSpace;
use super::BsplineSurface;
use crate::kept::Kept;
use crate::recent::Digest;
use crate::sweep::SweepSurface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::hash::Hash;
use std::sync::Arc;

/// How far a fitted offset may lie from the exact offset, at the same
/// parameters (mm).
pub const OFFSET_TOLERANCE: f64 = 0.1 * tol::LINEAR;

/// The offset is refused where `1 − d·κ` is below this (the distance is
/// within 2 % of a radius of curvature on the side the offset moves to).
pub const CURVATURE_MARGIN: f64 = 0.02;

/// The least degree of a fitted offset. Cubic: higher degrees need fewer
/// spans, but every later evaluation (projection, intersection, checks)
/// costs `(p + 1)²` terms, and that cost dominates a shell or thickness.
pub const OFFSET_DEGREE: usize = 3;

/// Most curvature samples per direction.
const CURVATURE_SAMPLES: usize = 200;

/// Why a free-form surface has no fitted offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OffsetFitError {
    /// The distance reaches a radius of curvature `radius` of the surface.
    Vanishes { radius: f64 },
    /// The fit did not reach [`OFFSET_TOLERANCE`]; `deviation` is the best.
    NotFitted { deviation: f64 },
}

impl std::fmt::Display for OffsetFitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OffsetFitError::Vanishes { radius } => {
                write!(f, "the offset reaches a radius of curvature {radius}")
            }
            OffsetFitError::NotFitted { deviation } => {
                write!(
                    f,
                    "the offset could not be fitted (deviation {deviation:e})"
                )
            }
        }
    }
}

impl std::error::Error for OffsetFitError {}

/// The principal curvatures from the first and second derivatives, signed
/// against the unit normal `n`.
fn curvatures(d1: [DVec3; 2], d2: [DVec3; 3], n: DVec3) -> Option<(f64, f64)> {
    let [su, sv] = d1;
    let [suu, suv, svv] = d2;
    let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
    let det = e * g - f * f;
    if !det.is_finite() || det <= 1e-24 * (e * g).max(1e-300) {
        return None;
    }
    let (l, m, nn) = (suu.dot(n), suv.dot(n), svv.dot(n));
    let k = (l * nn - m * m) / det;
    let h = (e * nn - 2.0 * f * m + g * l) / (2.0 * det);
    let disc = (h * h - k).max(0.0).sqrt();
    Some((h - disc, h + disc))
}

/// The worst radius where the offset by `d` folds, over the samples.
fn folds(
    d: f64,
    us: &[f64],
    vs: &[f64],
    curv: &dyn Fn(DVec2) -> Option<(f64, f64)>,
) -> Option<f64> {
    let mut worst: Option<f64> = None;
    for &u in us {
        for &v in vs {
            if let Some((k1, k2)) = curv(DVec2::new(u, v)) {
                for k in [k1, k2] {
                    if 1.0 - d * k < CURVATURE_MARGIN {
                        let r = 1.0 / k.abs();
                        worst = Some(worst.map_or(r, |w: f64| w.min(r)));
                    }
                }
            }
        }
    }
    worst
}

/// Curvature sample parameters of a space over `[a, b]`.
fn curvature_samples(space: &KnotSpace, a: f64, b: f64) -> Vec<f64> {
    let spans = space.breaks().len() - 1;
    let per = (CURVATURE_SAMPLES / spans.max(1)).clamp(1, 4);
    let n = (spans * per).clamp(4, CURVATURE_SAMPLES);
    (0..=n).map(|k| a + (b - a) * k as f64 / n as f64).collect()
}

/// How many times its own distance an offset is carried on past the sides
/// of its face, to meet the offset of a face that leans away from it.
const REACH: f64 = 4.0;

/// Offsets made lately, sized by their control points (some 25 MB).
static KEPT: Kept<Arc<FittedSurface>> = Kept::new(1 << 18);

/// The offset by `d` of the surface whose definition `surface` feeds to the
/// digest, as made before or by `make`: a shell whose part changed somewhere
/// else moves the same faces again.
fn kept_or(
    d: f64,
    surface: impl FnOnce(&mut Digest),
    make: impl FnOnce() -> Result<FittedSurface, OffsetFitError>,
) -> Result<FittedSurface, OffsetFitError> {
    let mut key = Digest::new();
    d.to_bits().hash(&mut key);
    surface(&mut key);
    let key = key.key();
    if let Some(fit) = KEPT.get(key) {
        return Ok(FittedSurface::clone(&fit));
    }
    let fit = make()?;
    KEPT.put(key, Arc::new(fit.clone()), fit.surface.points().len());
    Ok(fit)
}

impl BsplineSurface {
    /// How far past its domain in direction `dir` the offset by `d` is worth
    /// fitting: [`REACH`] times `d`, but one knot span at least. Farther out, a
    /// surface of many spans curls, and following that takes most of the fit's
    /// knots, in both directions.
    fn reach(&self, dir: usize, d: f64) -> f64 {
        let breaks = self.breaks(dir);
        let spans = breaks.windows(2).map(|w| w[1] - w[0]);
        let ends = [spans.clone().next(), spans.last()];
        let span = ends.into_iter().flatten().fold(0.0, f64::max);
        let [[u0, u1], [v0, v1]] = self.domain();
        let mut speed = f64::INFINITY;
        for along in [0.0, 0.25, 0.5, 0.75, 1.0] {
            for end in [0.0, 1.0] {
                let (a, b) = if dir == 0 { (end, along) } else { (along, end) };
                let uv = DVec2::new(u0 + (u1 - u0) * a, v0 + (v1 - v0) * b);
                speed = speed.min(self.d1(uv)[dir].length());
            }
        }
        (REACH * d.abs() / speed.max(f64::MIN_POSITIVE)).max(span)
    }

    /// The surface moved by `d` along its normal, fitted within
    /// [`OFFSET_TOLERANCE`]; see the module documentation.
    pub fn offset(&self, d: f64) -> Result<FittedSurface, OffsetFitError> {
        kept_or(d, |key| self.digest().hash(key), || self.offset_fit(d))
    }

    fn offset_fit(&self, d: f64) -> Result<FittedSurface, OffsetFitError> {
        let dom = self.domain();
        let base = [0, 1].map(|dir| {
            let s = self.space(dir);
            let q = s.degree().max(OFFSET_DEGREE);
            s.elevated(q, 1)
        });
        let curv = |uv: DVec2| self.curvatures(uv);
        let inner = [0, 1].map(|dir| curvature_samples(&base[dir], dom[dir][0], dom[dir][1]));
        if let Some(radius) = folds(d, &inner[0], &inner[1], &curv) {
            return Err(OffsetFitError::Vanishes { radius });
        }
        let point = |uv: DVec2| self.eval(uv) + self.normal(uv) * d;
        let weight = |uv: DVec2| self.denominator(uv);
        let target = FitTarget {
            point: &point,
            weight: self
                .is_rational()
                .then_some(&weight as &(dyn Fn(DVec2) -> f64 + Sync)),
        };
        // The widest extension whose offset does not fold.
        let mut last = None;
        for frac in [1.0, 0.25, 0.0] {
            let e = [0, 1].map(|dir| frac * self.extension(dir).min(self.reach(dir, d)));
            let spaces = [0, 1].map(|dir| base[dir].extended(e[dir], e[dir]));
            if frac > 0.0 {
                let ext = [0, 1].map(|dir| {
                    curvature_samples(&spaces[dir], dom[dir][0] - e[dir], dom[dir][1] + e[dir])
                });
                if folds(d, &ext[0], &ext[1], &curv).is_some() {
                    continue;
                }
            }
            let [su, sv] = spaces;
            match BsplineSurface::approximate(&target, su, sv, OFFSET_TOLERANCE) {
                Ok(fit) => return Ok(fit),
                Err(super::BsplineError::NotWithinTolerance { deviation }) => {
                    last = Some(deviation)
                }
                Err(_) => last = Some(f64::INFINITY),
            }
        }
        Err(OffsetFitError::NotFitted {
            deviation: last.unwrap_or(f64::INFINITY),
        })
    }
}

/// Extra check parameters across a swept offset fitted with one rational
/// span (its own checks lie at a quarter and three quarters only).
const SWEEP_V_CHECKS: [f64; 4] = [0.125, 0.375, 0.625, 0.875];

/// The swept fillet surface moved by `d` along its normal, fitted within
/// [`OFFSET_TOLERANCE`], periodic in `u` with the same parameters (`u ∈
/// [0, period)`, `v ∈ [0, 1]`).
///
/// The fit follows the sweep's own parameterisation: along `u` the cubic space
/// of its rows, one multiplicity more at every row knot (C1: the normal loses
/// one derivative of the C2 rows) and C0 at the joints; across `v` one rational
/// quadratic span with the sweep's own denominator. A section is a circular arc
/// whose normals meet at its centre, so its offset is the concentric arc with
/// the same weights: the offset needs three coefficients across where a
/// polynomial fit needs some fifty, and two per row piece along where a C0 fit
/// needs three. Checked against the exact offset also at [`SWEEP_V_CHECKS`]
/// across, refined where it is off. If that fit fails, the polynomial fit C0 at
/// every row knot is used.
pub fn offset_sweep(s: &SweepSurface, d: f64) -> Result<FittedSurface, OffsetFitError> {
    kept_or(d, |key| s.hash_definition(key), || fit_sweep_offset(s, d))
}

fn fit_sweep_offset(s: &SweepSurface, d: f64) -> Result<FittedSurface, OffsetFitError> {
    let period = s.period();
    let mut breaks = s.breaks_in(0.0, period);
    breaks.retain(|&b| b > 0.0 && b < period);
    breaks.insert(0, 0.0);
    breaks.push(period);
    breaks.dedup();
    let n = breaks.len();
    let not_fitted = OffsetFitError::NotFitted {
        deviation: f64::INFINITY,
    };
    let q = OFFSET_DEGREE;
    let dense = KnotSpace::new(q, breaks.clone(), vec![q; n], true).map_err(|_| not_fitted)?;
    let sv = KnotSpace::uniform(q, 0.0, 1.0, 2, false).map_err(|_| not_fitted)?;
    let curv = |uv: DVec2| curvatures(s.d1(uv), s.d2(uv), s.normal(uv));
    let us = curvature_samples(&dense, 0.0, period);
    let vs = curvature_samples(&sv, 0.0, 1.0);
    if let Some(radius) = folds(d, &us, &vs, &curv) {
        return Err(OffsetFitError::Vanishes { radius });
    }
    let point = |uv: DVec2| s.eval(uv) + s.normal(uv) * d;
    let weight = |uv: DVec2| s.denominator(uv);
    // The sweep's own space: C1 at the row knots, C0 at the joints (the
    // last break is the first plus the period).
    let joints = s.joints();
    let mults = breaks
        .iter()
        .map(|&b| {
            let b = if b == period { 0.0 } else { b };
            if joints.contains(&b) {
                q
            } else {
                q - 1
            }
        })
        .collect();
    let own = KnotSpace::new(q, breaks, mults, true);
    let across = KnotSpace::uniform(2, 0.0, 1.0, 1, false);
    if let (Ok(su), Ok(sv)) = (own, across) {
        let target = FitTarget {
            point: &point,
            weight: Some(&weight),
        };
        let fit = BsplineSurface::approximate_checked(
            &target,
            su,
            sv,
            OFFSET_TOLERANCE,
            [&[], &SWEEP_V_CHECKS],
        );
        if let Ok(fit) = fit {
            return Ok(fit);
        }
    }
    // The polynomial fit, C0 at every row knot.
    let target = FitTarget {
        point: &point,
        weight: None,
    };
    BsplineSurface::approximate(&target, dense, sv, OFFSET_TOLERANCE).map_err(|e| match e {
        super::BsplineError::NotWithinTolerance { deviation } => {
            OffsetFitError::NotFitted { deviation }
        }
        _ => not_fitted,
    })
}
