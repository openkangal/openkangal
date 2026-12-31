// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tensor-product surface fitting (docs/design/surface-fitting.md §2):
//! interpolation of a grid of points, least-squares fit of a sampled grid in
//! given spline spaces, adaptive approximation of a function within a
//! tolerance, and the fitted offset of a free-form surface.
//!
//! All fits are separable: the 1D fit along `v` of every sample row, then
//! the 1D fit along `u` of every column of the intermediate coefficients.
//! For a full grid this is the tensor-product least-squares fit (the
//! projector is the Kronecker product of the two 1D projectors). Rational
//! fits work on homogeneous coordinates: the numerator `W·S` and the
//! denominator `W` are fitted by the same linear projector, so a target in
//! the space (an exact NURBS) is reproduced with its weights.

use super::fit::Parametrization;
use super::refine::solve_sparse;
use super::space::{basis_at, KnotSpace, Projector};
use super::{Bspline, BsplineError, BsplineSurface};
use crate::parallel::map_if;
use crate::tol;
use glam::{DVec2, DVec3};

/// Most coefficients per direction an adaptive fit may use.
pub const MAX_FIT_COUNT: usize = 1024;

/// A refinement round whose deviation is above this fraction of the best
/// one before it has stalled.
const STALL_RATIO: f64 = 0.8;

/// Most stalled rounds in a row before the fit gives up.
const MAX_STALLS: usize = 2;

/// Fewer points than this take a few milliseconds: not worth the threads,
/// which on a busy machine have to be waited for.
const FEW_POINTS: usize = 4096;

/// `f` over the grid `us × vs`, `u` major.
fn over_grid<T: Send>(us: &[f64], vs: &[f64], f: impl Fn(DVec2) -> T + Sync) -> Vec<T> {
    let rows = map_if(us.len() * vs.len() > FEW_POINTS, us.len(), |i| {
        crate::interrupt::stop_here();
        let at = |&v: &f64| f(DVec2::new(us[i], v));
        vs.iter().map(at).collect::<Vec<T>>()
    });
    rows.into_iter().flatten().collect()
}

/// The coefficient grid (distinct, `u` major) of the separable fit of
/// `values` (`us.len() · vs.len()`, `u` major) sampled at `us × vs`.
pub(crate) fn fit_grid(
    pu: &Projector,
    pv: &Projector,
    nu: usize,
    values: &[[f64; 4]],
) -> Vec<[f64; 4]> {
    let ns_v = values.len() / nu;
    // Along v, row by row.
    let rows: Vec<Vec<[f64; 4]>> = (0..nu)
        .map(|i| pv.apply(&values[i * ns_v..(i + 1) * ns_v]))
        .collect();
    let cv = rows.first().map_or(0, |r| r.len());
    // Along u, column by column.
    let mut out = Vec::new();
    let mut cols = Vec::with_capacity(cv);
    for j in 0..cv {
        let col: Vec<[f64; 4]> = rows.iter().map(|r| r[j]).collect();
        cols.push(pu.apply(&col));
    }
    let cu = cols.first().map_or(0, |c| c.len());
    out.reserve(cu * cv);
    for i in 0..cu {
        for c in &cols {
            out.push(c[i]);
        }
    }
    out
}

/// The surface of the spaces `su × sv` with the distinct homogeneous
/// coefficients `coeffs` (`u` major); `rational` keeps the weights.
pub(crate) fn surface_from(
    su: &KnotSpace,
    sv: &KnotSpace,
    coeffs: &[[f64; 4]],
    rational: bool,
) -> Result<BsplineSurface, BsplineError> {
    let (du, dv) = (su.count(), sv.count());
    let (nu, nv) = (su.full_count(), sv.full_count());
    let mut points = Vec::with_capacity(nu * nv);
    let mut weights = Vec::with_capacity(nu * nv);
    for i in 0..nu {
        for j in 0..nv {
            let c = coeffs[(i % du) * dv + (j % dv)];
            let w = if rational { c[3] } else { 1.0 };
            if !(w > 0.0 && w.is_finite()) {
                return Err(BsplineError::BadWeight { index: i * nv + j });
            }
            points.push(DVec3::new(c[0], c[1], c[2]) / w);
            weights.push(w);
        }
    }
    BsplineSurface::new_periodic(
        [su.degree(), sv.degree()],
        [su.knots(), sv.knots()],
        [nu, nv],
        points,
        rational.then_some(weights),
        [su.is_periodic(), sv.is_periodic()],
    )
    .map_err(|_| BsplineError::Singular)
}

/// The result of an adaptive surface fit.
#[derive(Clone, Debug, PartialEq)]
pub struct FittedSurface {
    pub surface: BsplineSurface,
    /// The largest distance found between the fit and the target at the
    /// check points, at the same parameters.
    pub deviation: f64,
}

/// The target of an adaptive fit: a point function, with an optional
/// weight function (the denominator of a rational target).
pub struct FitTarget<'a> {
    pub point: &'a (dyn Fn(DVec2) -> DVec3 + Sync),
    pub weight: Option<&'a (dyn Fn(DVec2) -> f64 + Sync)>,
}

impl BsplineSurface {
    /// The surface through the grid `points[i][j]` (`i` along `u`, `j`
    /// along `v`; every row as long), exact at every point: parameters by
    /// `parametrization`, averaged over the rows and the columns, knots
    /// averaged from them (closed directions: periodic, the closing segment
    /// from the last row back to the first). Degrees are lowered when there
    /// are too few points.
    pub fn interpolate_grid(
        points: &[Vec<DVec3>],
        degree: [usize; 2],
        parametrization: Parametrization,
        closed: [bool; 2],
    ) -> Result<BsplineSurface, BsplineError> {
        let nu = points.len();
        let nv = points.first().map_or(0, |r| r.len());
        if nu < 2 || nv < 2 || points.iter().any(|r| r.len() != nv) {
            return Err(BsplineError::TooFewFitPoints {
                found: nu.min(nv),
                needed: 2,
            });
        }
        let column = |j: usize| points.iter().map(|r| r[j]).collect::<Vec<_>>();
        let up = averaged_params(
            &(0..nv).map(column).collect::<Vec<_>>(),
            parametrization,
            closed[0],
        )?;
        let vp = averaged_params(points, parametrization, closed[1])?;
        // Rows along v, then the control columns along u.
        let rows = points
            .iter()
            .map(|r| Bspline::interpolate_at(r, &vp, degree[1], closed[1]))
            .collect::<Result<Vec<_>, _>>()?;
        let n_v = rows[0].points().len();
        let mut cols = Vec::with_capacity(n_v);
        for j in 0..n_v {
            let col: Vec<DVec3> = rows.iter().map(|r| r.points()[j]).collect();
            cols.push(Bspline::interpolate_at(&col, &up, degree[0], closed[0])?);
        }
        let n_u = cols[0].points().len();
        let mut pts = Vec::with_capacity(n_u * n_v);
        for i in 0..n_u {
            for c in &cols {
                pts.push(c.points()[i]);
            }
        }
        BsplineSurface::new_periodic(
            [cols[0].degree(), rows[0].degree()],
            [cols[0].knots().to_vec(), rows[0].knots().to_vec()],
            [n_u, n_v],
            pts,
            None,
            closed,
        )
        .map_err(|_| BsplineError::Singular)
    }

    /// The least-squares surface of the spaces `su × sv` through the grid
    /// `points` sampled at `us × vs` (`points[i·vs.len() + j]` at
    /// `(us[i], vs[j])`). Clamped directions whose samples reach both ends
    /// of the domain interpolate the boundary rows exactly.
    pub fn fit_grid(
        su: &KnotSpace,
        sv: &KnotSpace,
        us: &[f64],
        vs: &[f64],
        points: &[DVec3],
    ) -> Result<BsplineSurface, BsplineError> {
        if points.len() != us.len() * vs.len() {
            return Err(BsplineError::KnotCount {
                expected: us.len() * vs.len(),
                found: points.len(),
            });
        }
        let pu = Projector::new(su, us)?;
        let pv = Projector::new(sv, vs)?;
        let values: Vec<[f64; 4]> = points.iter().map(|p| [p.x, p.y, p.z, 1.0]).collect();
        let c = fit_grid(&pu, &pv, us.len(), &values);
        surface_from(su, sv, &c, false)
    }

    /// A surface within `tolerance` of `target` over the domain of the
    /// spaces `su × sv`, at the same parameters (a parametric error bound,
    /// which bounds the distance too).
    ///
    /// Adaptive: every span is sampled at `degree + 2` points per
    /// direction, the separable least-squares fit is checked at the
    /// midpoints between samples, and every span with a check beyond the
    /// tolerance is halved (in the direction the check point lies between
    /// samples). A rational target gives a rational fit with the fitted
    /// denominator as weights. Errors: `NotWithinTolerance` with the best
    /// deviation when [`MAX_FIT_COUNT`] coefficients per direction do not
    /// reach the tolerance.
    pub fn approximate(
        target: &FitTarget,
        su: KnotSpace,
        sv: KnotSpace,
        tolerance: f64,
    ) -> Result<FittedSurface, BsplineError> {
        BsplineSurface::approximate_checked(target, su, sv, tolerance, [&[], &[]])
    }

    /// [`BsplineSurface::approximate`], checked also at the parameters
    /// `extra[dir]` of each direction (with the other direction at its
    /// samples and between them). A start space coarser than the target's
    /// own pieces (a fillet swept along hundreds of sampled sections) passes
    /// the midpoints of those pieces here, so that an error inside a piece
    /// the fit's own checks step over is still seen.
    pub fn approximate_checked(
        target: &FitTarget,
        su: KnotSpace,
        sv: KnotSpace,
        tolerance: f64,
        extra: [&[f64]; 2],
    ) -> Result<FittedSurface, BsplineError> {
        if !(tolerance.is_finite() && tolerance > 0.0) {
            return Err(BsplineError::BadParameter);
        }
        let (mut su, mut sv) = (su, sv);
        let mut best = f64::INFINITY;
        let mut stalls = 0;
        loop {
            // Interpolation at the Greville points: the fit is exact at its
            // samples, so a check between samples in one direction only
            // sees the error of that direction.
            let us = su.greville();
            let vs = sv.greville();
            let pu = Projector::new(&su, &us)?;
            let pv = Projector::new(&sv, &vs)?;
            let hom = |uv: DVec2| {
                let p = (target.point)(uv);
                let w = target.weight.map_or(1.0, |f| f(uv));
                [p.x * w, p.y * w, p.z * w, w]
            };
            let values = over_grid(&us, &vs, hom);
            let c = fit_grid(&pu, &pv, us.len(), &values);
            let surface = surface_from(&su, &sv, &c, target.weight.is_some())?;
            // Checks: between samples in u, in v, and in both.
            let mid = |s: &[f64], periodic: bool, end: f64| -> Vec<f64> {
                let mut m: Vec<f64> = s.windows(2).map(|w| 0.5 * (w[0] + w[1])).collect();
                if periodic {
                    m.push(0.5 * (s[s.len() - 1] + end));
                }
                m
            };
            let (mut um, mut vm) = (
                mid(&us, su.is_periodic(), su.domain()[1]),
                mid(&vs, sv.is_periodic(), sv.domain()[1]),
            );
            um.extend_from_slice(extra[0]);
            vm.extend_from_slice(extra[1]);
            // Every check with its error and the directions it speaks for.
            let mut checks: Vec<(DVec2, f64, bool, bool)> = Vec::new();
            let check = |uv: DVec2| {
                let e = surface.eval(uv).distance((target.point)(uv));
                (uv, if e.is_finite() { e } else { f64::INFINITY })
            };
            for (us, vs, mark_u, mark_v) in [
                (&um, &vs, true, false),
                (&us, &vm, false, true),
                (&um, &vm, true, true),
            ] {
                let found = over_grid(us, vs, check).into_iter();
                checks.extend(found.map(|(uv, e)| (uv, e, mark_u, mark_v)));
            }
            let deviation = checks.iter().fold(0.0_f64, |m, c| m.max(c.1));
            if deviation <= tolerance {
                return Ok(FittedSurface { surface, deviation });
            }
            // A round that did not lower the deviation markedly is a stall
            // (halving the marked spans did not reach the error). After a
            // stall every span of both directions is halved. Too many
            // stalls in a row end the fit.
            let stalled = deviation > STALL_RATIO * best;
            stalls = if stalled { stalls + 1 } else { 0 };
            best = best.min(deviation);
            if stalls > MAX_STALLS {
                return Err(BsplineError::NotWithinTolerance { deviation: best });
            }
            let mut bad_u = vec![stalled; su.breaks().len() - 1];
            let mut bad_v = vec![stalled; sv.breaks().len() - 1];
            // Checks between samples in one direction mark that direction;
            // a check between samples in both marks both only where neither
            // direction was found bad on its own.
            for &(uv, e, mark_u, mark_v) in &checks {
                if e > tolerance && mark_u != mark_v {
                    if mark_u {
                        bad_u[su.span_of(uv.x)] = true;
                    } else {
                        bad_v[sv.span_of(uv.y)] = true;
                    }
                }
            }
            for &(uv, e, mark_u, mark_v) in &checks {
                let (iu, iv) = (su.span_of(uv.x), sv.span_of(uv.y));
                if e > tolerance && mark_u && mark_v && !bad_u[iu] && !bad_v[iv] {
                    bad_u[iu] = true;
                    bad_v[iv] = true;
                }
            }
            let refine = |s: &KnotSpace, bad: &[bool]| -> KnotSpace {
                let b = s.breaks().to_vec();
                let mut out = s.clone();
                for (k, &is_bad) in bad.iter().enumerate() {
                    if is_bad {
                        out = out.with_break(0.5 * (b[k] + b[k + 1]), 1);
                    }
                }
                out
            };
            // A direction that would grow past MAX_FIT_COUNT stays as it is; the
            // other one may still be refined (a fillet along a sampled spine has
            // many pieces along it, few across).
            let keep = |n: KnotSpace, old: &KnotSpace| {
                if n.count() > MAX_FIT_COUNT {
                    old.clone()
                } else {
                    n
                }
            };
            let (nsu, nsv) = (
                keep(refine(&su, &bad_u), &su),
                keep(refine(&sv, &bad_v), &sv),
            );
            if nsu.count() == su.count() && nsv.count() == sv.count() {
                return Err(BsplineError::NotWithinTolerance { deviation: best });
            }
            su = nsu;
            sv = nsv;
        }
    }

    /// The space of direction `dir` of this surface.
    pub fn space(&self, dir: usize) -> KnotSpace {
        KnotSpace::of_knots(
            self.degree()[dir],
            self.knots(dir),
            self.count()[dir],
            self.periodic()[dir],
        )
    }

    /// The denominator `W(u, v) = Σ N_i N_j w_ij` (1 for a non-rational
    /// surface), at parameters brought into the defined range.
    pub fn denominator(&self, uv: DVec2) -> f64 {
        if !self.is_rational() {
            return 1.0;
        }
        let uv = DVec2::new(self.param(0, uv.x), self.param(1, uv.y));
        let [p, q] = self.degree();
        let [nu, nv] = self.count();
        let su = basis_at(self.knots(0), p, nu, uv.x, 0);
        let sv = basis_at(self.knots(1), q, nv, uv.y, 0);
        let mut w = 0.0;
        for (r, bu) in su.1.iter().enumerate() {
            for (c, bv) in sv.1.iter().enumerate() {
                w += bu * bv * self.weight((su.0 + r) * nv + sv.0 + c);
            }
        }
        w
    }

    /// Whether the weights do not change along direction `dir` (every
    /// control line along `dir` has one weight), so the polynomial
    /// continuation of the end spans keeps the denominator positive.
    pub fn weights_constant_along(&self, dir: usize) -> bool {
        let Some(w) = self.weights() else {
            return true;
        };
        let [nu, nv] = self.count();
        if dir == 0 {
            (0..nv).all(|j| (0..nu).all(|i| w[i * nv + j] == w[j]))
        } else {
            (0..nu).all(|i| (0..nv).all(|j| w[i * nv + j] == w[i * nv]))
        }
    }
}

/// Parameters for interpolating every one of `lines` (each a list of points
/// along the same direction, all as long), averaged over the lines: open,
/// one per point; closed, one more for the return to the first point.
pub(crate) fn averaged_params(
    lines: &[Vec<DVec3>],
    kind: Parametrization,
    closed: bool,
) -> Result<Vec<f64>, BsplineError> {
    let n = lines.first().map_or(0, |l| l.len());
    let steps = if closed { n } else { n - 1 };
    let mut acc = vec![0.0; steps + 1];
    let mut used = 0usize;
    for line in lines {
        let d: Vec<f64> = (0..steps)
            .map(|k| {
                let dist = line[(k + 1) % n].distance(line[k]);
                match kind {
                    Parametrization::ChordLength => dist,
                    Parametrization::Centripetal => dist.sqrt(),
                }
            })
            .collect();
        let total: f64 = d.iter().sum();
        if !total.is_finite() || total <= tol::LINEAR {
            continue;
        }
        let mut s = 0.0;
        for k in 0..steps {
            s += d[k];
            acc[k + 1] += s / total;
        }
        used += 1;
    }
    if used == 0 {
        return Err(BsplineError::CoincidentPoints { index: 1 });
    }
    let mut out: Vec<f64> = acc.iter().map(|a| a / used as f64).collect();
    out[0] = 0.0;
    out[steps] = 1.0;
    if out.windows(2).any(|w| w[1] <= w[0]) {
        return Err(BsplineError::CoincidentPoints { index: 1 });
    }
    Ok(out)
}

/// A clamped curve in homogeneous coordinates: degree, knots, coefficients.
pub(crate) type HomCurve = (usize, Vec<f64>, Vec<[f64; 4]>);

/// The clamped interpolation of homogeneous `values` at `params` (strictly
/// increasing) by degree `degree` (lowered to fit), with optional first
/// derivatives at the two ends: knots averaged from the parameters (an end
/// counted twice when it has a derivative). Returns the degree used, the
/// knots and the coefficients.
pub(crate) fn interpolate_hom(
    values: &[[f64; 4]],
    params: &[f64],
    degree: usize,
    d0: Option<[f64; 4]>,
    d1: Option<[f64; 4]>,
) -> Result<HomCurve, BsplineError> {
    let m = values.len();
    if m < 2 || params.len() != m {
        return Err(BsplineError::TooFewFitPoints {
            found: m,
            needed: 2,
        });
    }
    let n = m + usize::from(d0.is_some()) + usize::from(d1.is_some());
    let p = degree.clamp(1, n - 1);
    let mut s = Vec::with_capacity(n);
    if d0.is_some() {
        s.push(params[0]);
    }
    s.extend_from_slice(params);
    if d1.is_some() {
        s.push(params[m - 1]);
    }
    let (a, b) = (params[0], params[m - 1]);
    let mut knots = vec![a; p + 1];
    for j in 1..n - p {
        knots.push(s[j..j + p].iter().sum::<f64>() / p as f64);
    }
    knots.extend(std::iter::repeat_n(b, p + 1));
    let mut rows = Vec::with_capacity(n);
    let mut rhs = Vec::with_capacity(n);
    let row = |t: f64, der: usize| {
        let (first, vals) = basis_at(&knots, p, n, t, der);
        vals.into_iter()
            .enumerate()
            .map(|(k, v)| (first + k, v))
            .collect::<Vec<_>>()
    };
    for (k, v) in values.iter().enumerate() {
        rows.push(row(params[k], 0));
        rhs.push(*v);
        if k == 0 {
            if let Some(d) = d0 {
                rows.push(row(a, 1));
                rhs.push(d);
            }
        }
        if k == m - 2 {
            if let Some(d) = d1 {
                rows.push(row(b, 1));
                rhs.push(d);
            }
        }
    }
    let mut x = solve_sparse(rows, rhs)?;
    x[0] = values[0];
    x[n - 1] = values[m - 1];
    Ok((p, knots, x))
}
