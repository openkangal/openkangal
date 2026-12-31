// SPDX-License-Identifier: AGPL-3.0-or-later
//! Global interpolation: the B-spline through an ordered list of points,
//! with optional end tangent directions, open or closed (periodic).
//!
//! Parameters `ū_k` by chord length (`ū_k − ū_{k−1} ∝ |Q_k − Q_{k−1}|`) or
//! centripetal (`∝ |Q_k − Q_{k−1}|^½`), normalised to `[0, 1]`. Open curves
//! are clamped, their inner knots averaged from the parameters (each end
//! parameter counted twice when that end has a tangent); closed curves are
//! periodic with knots at the parameters (odd degree) or between them (even
//! degree). One linear system (`C(ū_k) = Q_k`, `C'(ū_0) = L·d_0`,
//! `C'(ū_n) = L·d_n` with `L` the total chord length) gives the control
//! points.

use super::refine::{find_span, solve, solve_sparse};
use super::{basis_ders, basis_values, Bspline, BsplineError, Vector, H};
use crate::tol;

/// How interpolation parameters are spaced.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Parametrization {
    /// Proportional to the distance between neighbours.
    #[default]
    ChordLength,
    /// Proportional to the square root of the distance (less overshoot at
    /// sharp turns).
    Centripetal,
}

/// Options of [`Bspline::interpolate`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interpolation<P> {
    /// The degree (lowered when there are too few points); default 3.
    pub degree: usize,
    pub parametrization: Parametrization,
    /// Direction of the tangent at the first point (any length).
    pub start_tangent: Option<P>,
    /// Direction of the tangent at the last point (any length).
    pub end_tangent: Option<P>,
    /// A closed (periodic) curve through the points; the closing segment
    /// runs from the last point back to the first. Tangents are not
    /// supported for closed curves.
    pub closed: bool,
}

impl<P> Default for Interpolation<P> {
    fn default() -> Self {
        Interpolation {
            degree: 3,
            parametrization: Parametrization::ChordLength,
            start_tangent: None,
            end_tangent: None,
            closed: false,
        }
    }
}

fn params<P: Vector>(pts: &[P], kind: Parametrization) -> Result<(Vec<f64>, f64), BsplineError> {
    let mut u = vec![0.0];
    let mut total = 0.0;
    for k in 1..pts.len() {
        let d = (pts[k] - pts[k - 1]).norm();
        if !d.is_finite() {
            return Err(BsplineError::NotFinite);
        }
        if d <= tol::LINEAR {
            return Err(BsplineError::CoincidentPoints { index: k });
        }
        total += d;
        let step = match kind {
            Parametrization::ChordLength => d,
            Parametrization::Centripetal => d.sqrt(),
        };
        u.push(u[k - 1] + step);
    }
    let last = u[u.len() - 1];
    for v in &mut u {
        *v /= last;
    }
    let n = u.len();
    u[n - 1] = 1.0;
    Ok((u, total))
}

fn direction<P: Vector>(d: Option<P>) -> Result<Option<P>, BsplineError> {
    match d {
        None => Ok(None),
        Some(d) => {
            let l = d.norm();
            if !(l.is_finite() && l > 0.0) {
                return Err(BsplineError::BadTangent);
            }
            Ok(Some(d / l))
        }
    }
}

impl<P: Vector> Bspline<P> {
    /// The curve through `points` in order; see the module documentation.
    /// Errors: fewer than 2 points (3 distinct for a closed curve),
    /// coincident neighbours, a zero tangent, tangents on a closed curve.
    pub fn interpolate(points: &[P], opts: &Interpolation<P>) -> Result<Self, BsplineError> {
        if points.iter().any(|p| !p.finite()) {
            return Err(BsplineError::NotFinite);
        }
        if opts.degree == 0 || opts.degree > super::MAX_DEGREE {
            return Err(BsplineError::BadDegree {
                degree: opts.degree,
            });
        }
        let d0 = direction(opts.start_tangent)?;
        let d1 = direction(opts.end_tangent)?;
        if opts.closed {
            if d0.is_some() || d1.is_some() {
                return Err(BsplineError::BadTangent);
            }
            return interpolate_closed(points, opts);
        }
        if points.len() < 2 {
            return Err(BsplineError::TooFewFitPoints {
                found: points.len(),
                needed: 2,
            });
        }
        let (u, chord) = params(points, opts.parametrization)?;
        let n_pts = points.len();
        let n = n_pts + usize::from(d0.is_some()) + usize::from(d1.is_some());
        let p = opts.degree.min(n - 1);
        // The parameter sequence the knots are averaged from: one entry per
        // control point (an end parameter twice when it has a tangent).
        let mut s = Vec::with_capacity(n);
        if d0.is_some() {
            s.push(u[0]);
        }
        s.extend_from_slice(&u);
        if d1.is_some() {
            s.push(u[n_pts - 1]);
        }
        let mut knots = vec![0.0; p + 1];
        for j in 1..n - p {
            knots.push(s[j..j + p].iter().sum::<f64>() / p as f64);
        }
        knots.extend(std::iter::repeat_n(1.0, p + 1));

        let mut a = Vec::with_capacity(n);
        let mut rhs = Vec::with_capacity(n);
        let row = |t: f64, der: usize| {
            let span = find_span(&knots, p, n, t);
            let b = basis_ders(&knots, p, span, t)[der];
            let mut r = vec![0.0; n];
            for k in 0..=p {
                r[span - p + k] = b[k];
            }
            r
        };
        let h = |v: P| H { p: v, w: 0.0 }.coords();
        for (k, &q) in points.iter().enumerate() {
            a.push(row(u[k], 0));
            rhs.push(h(q));
            if k == 0 {
                if let Some(d) = d0 {
                    a.push(row(0.0, 1));
                    rhs.push(h(d * chord));
                }
            }
            if k == n_pts - 2 {
                if let Some(d) = d1 {
                    a.push(row(1.0, 1));
                    rhs.push(h(d * chord));
                }
            }
        }
        let x = solve(a, rhs)?;
        let mut pts: Vec<P> = x.iter().map(|c| P::from_coords(&c[..P::DIM])).collect();
        // The ends are interpolated: keep them bit-exact.
        pts[0] = points[0];
        pts[n - 1] = points[n_pts - 1];
        Bspline::new(p, knots, pts, None)
    }
}

fn interpolate_closed<P: Vector>(
    points: &[P],
    opts: &Interpolation<P>,
) -> Result<Bspline<P>, BsplineError> {
    let mut pts = points.to_vec();
    if pts.len() >= 2 && (pts[0] - pts[pts.len() - 1]).norm() <= tol::LINEAR {
        pts.pop();
    }
    let m = pts.len();
    if m < 3 {
        return Err(BsplineError::TooFewFitPoints {
            found: m,
            needed: 3,
        });
    }
    let mut ring = pts.clone();
    ring.push(pts[0]);
    let (u, _) = params(&ring, opts.parametrization)?;
    Bspline::interpolate_at(&pts, &u, opts.degree, true)
}

/// Strictly increasing and finite.
fn increasing(u: &[f64]) -> bool {
    u.iter().all(|v| v.is_finite()) && u.windows(2).all(|w| w[1] > w[0])
}

impl<P: Vector> Bspline<P> {
    /// The curve through `points` at the given parameters (no tangents).
    ///
    /// Open (`closed == false`): one parameter per point, strictly
    /// increasing; the result is clamped over `[params[0], params[n-1]]`
    /// with knots averaged from the parameters (the degree is lowered when
    /// there are too few points).
    ///
    /// Closed: `params` has one entry more than `points`, the last being the
    /// parameter where the curve returns to `points[0]`; the result is
    /// periodic over `[params[0], params[m]]` with knots at the parameters
    /// (odd degree) or between them (even degree).
    pub fn interpolate_at(
        points: &[P],
        params: &[f64],
        degree: usize,
        closed: bool,
    ) -> Result<Self, BsplineError> {
        if points.iter().any(|p| !p.finite()) {
            return Err(BsplineError::NotFinite);
        }
        if degree == 0 || degree > super::MAX_DEGREE {
            return Err(BsplineError::BadDegree { degree });
        }
        let n = points.len();
        let expected = if closed { n + 1 } else { n };
        if params.len() != expected {
            return Err(BsplineError::KnotCount {
                expected,
                found: params.len(),
            });
        }
        if !increasing(params) {
            return Err(BsplineError::BadParameter);
        }
        if closed {
            return interpolate_periodic(points, params, degree);
        }
        if n < 2 {
            return Err(BsplineError::TooFewFitPoints {
                found: n,
                needed: 2,
            });
        }
        let p = degree.min(n - 1);
        let inner = (1..n - p)
            .map(|j| params[j..j + p].iter().sum::<f64>() / p as f64)
            .collect();
        through(points, params, p, inner)
    }

    /// The cubic through `points` at the increasing `params` that leaves the
    /// first with the derivative `ends[0]` and reaches the last with
    /// `ends[1]`; its knots are the parameters.
    pub fn interpolate_clamped(
        points: &[P],
        params: &[f64],
        ends: [P; 2],
    ) -> Result<Self, BsplineError> {
        let n = points.len();
        if n < 2 {
            return Err(BsplineError::TooFewFitPoints {
                found: n,
                needed: 2,
            });
        }
        if params.len() != n || !increasing(params) {
            return Err(BsplineError::BadParameter);
        }
        if points.iter().chain(&ends).any(|p| !p.finite()) {
            return Err(BsplineError::NotFinite);
        }
        let (a, b) = (params[0], params[n - 1]);
        let mut knots = vec![a; 4];
        knots.extend(&params[1..n - 1]);
        knots.extend([b; 4]);
        let m = n + 2;
        // An end's derivative is three times the way to the next control
        // point over the knot span there.
        let second = points[0] + ends[0] * ((params[1] - a) / 3.0);
        let before = points[n - 1] - ends[1] * ((b - params[n - 2]) / 3.0);
        let known = |i: usize, p: P| (vec![(i, 1.0)], H { p, w: 0.0 }.coords());
        let mut all = vec![known(0, points[0]), known(1, second)];
        for k in 1..n - 1 {
            let span = find_span(&knots, 3, m, params[k]);
            let bas = basis_values(&knots, 3, span, params[k]);
            all.push((
                (0..=3).map(|j| (span - 3 + j, bas[j])).collect(),
                H {
                    p: points[k],
                    w: 0.0,
                }
                .coords(),
            ));
        }
        all.push(known(m - 2, before));
        all.push(known(m - 1, points[n - 1]));
        let (rows, rhs) = all.into_iter().unzip();
        let x = solve_sparse(rows, rhs)?;
        let mut pts: Vec<P> = x.iter().map(|c| P::from_coords(&c[..P::DIM])).collect();
        pts[0] = points[0];
        pts[m - 1] = points[n - 1];
        Bspline::new(3, knots, pts, None)
    }

    /// The cubic through `points` at the increasing `params` whose knots are
    /// the parameters themselves but the second and the second last: a cubic
    /// spline with its knots among them comes back as it was.
    pub fn interpolate_on_nodes(points: &[P], params: &[f64]) -> Result<Self, BsplineError> {
        let n = points.len();
        if n < 5 {
            return Self::interpolate_at(points, params, 3, false);
        }
        if params.len() != n || !increasing(params) || points.iter().any(|p| !p.finite()) {
            return Err(BsplineError::BadParameter);
        }
        through(points, params, 3, params[2..n - 2].to_vec())
    }
}

/// The curve of degree `p` through `points` at `params` with the knots
/// `inner` between its ends.
fn through<P: Vector>(
    points: &[P],
    params: &[f64],
    p: usize,
    inner: Vec<f64>,
) -> Result<Bspline<P>, BsplineError> {
    let n = points.len();
    let (a, b) = (params[0], params[n - 1]);
    let mut knots = vec![a; p + 1];
    knots.extend(inner);
    knots.extend(std::iter::repeat_n(b, p + 1));
    let mut rows = Vec::with_capacity(n);
    let mut rhs = Vec::with_capacity(n);
    for (k, &q) in points.iter().enumerate() {
        let t = params[k];
        let span = find_span(&knots, p, n, t);
        let bas = basis_values(&knots, p, span, t);
        rows.push((0..=p).map(|j| (span - p + j, bas[j])).collect());
        rhs.push(H { p: q, w: 0.0 }.coords());
    }
    let x = solve_sparse(rows, rhs)?;
    let mut pts: Vec<P> = x.iter().map(|c| P::from_coords(&c[..P::DIM])).collect();
    pts[0] = points[0];
    pts[n - 1] = points[n - 1];
    Bspline::new(p, knots, pts, None)
}

fn interpolate_periodic<P: Vector>(
    pts: &[P],
    u: &[f64],
    degree: usize,
) -> Result<Bspline<P>, BsplineError> {
    let m = pts.len();
    if m < 3 {
        return Err(BsplineError::TooFewFitPoints {
            found: m,
            needed: 3,
        });
    }
    let p = degree.min(m - 1);
    let period = u[m] - u[0];
    let knots: Vec<f64> = if p % 2 == 1 {
        u.to_vec()
    } else {
        // Between the parameters; the last knot is the first plus the period.
        let mut k: Vec<f64> = (0..m).map(|j| 0.5 * (u[j] + u[j + 1])).collect();
        k.push(k[0] + period);
        k
    };
    // A periodic curve with placeholder points gives the basis functions;
    // each column folds modulo m onto the distinct points.
    let probe = Bspline::periodic(p, &knots, vec![P::ZERO; m], None)?;
    let mut rows: Vec<Vec<(usize, f64)>> = Vec::with_capacity(m);
    let mut rhs = Vec::with_capacity(m);
    for (k, &q) in pts.iter().enumerate() {
        let t = probe.normalize(u[k]);
        let span = probe.span(t);
        let b = probe.basis(span, t)[0];
        rows.push((0..=p).map(|r| ((span - p + r) % m, b[r])).collect());
        rhs.push(H { p: q, w: 0.0 }.coords());
    }
    // Rotate the unknowns so the largest entry of row 0 sits on the
    // diagonal: the cyclic band then runs along it.
    let shift = rows[0]
        .iter()
        .max_by(|x, y| x.1.total_cmp(&y.1))
        .map_or(0, |e| e.0);
    let rotated = rows
        .into_iter()
        .map(|r| {
            r.into_iter()
                .map(|(c, v)| ((c + m - shift) % m, v))
                .collect()
        })
        .collect();
    let x = solve_sparse(rotated, rhs)?;
    let d: Vec<P> = (0..m)
        .map(|c| {
            let xc = &x[(c + m - shift) % m];
            P::from_coords(&xc[..P::DIM])
        })
        .collect();
    Bspline::periodic(p, &knots, d, None)
}

/// The result of [`Bspline::approximate`].
#[derive(Clone, Debug, PartialEq)]
pub struct Approximation<P: Vector> {
    pub curve: Bspline<P>,
    /// The reference parameters of the interpolated samples, in order.
    pub samples: Vec<f64>,
    /// The largest distance found from a check point of the reference curve
    /// to the fitted curve (three checks between every two samples).
    pub deviation: f64,
}

/// Most samples [`Bspline::approximate`] uses before it gives up.
const MAX_SAMPLES: usize = 4096;

impl<P: Vector> Bspline<P> {
    /// A B-spline within `tol` of the reference curve `f` over `[t0, t1]`
    /// (closed: `f(t1) = f(t0)` and the result is periodic).
    ///
    /// Adaptive interpolation: samples of `f` start evenly spread; the curve
    /// of degree `degree` through them (chord-length parameters) is checked
    /// at the quarter points of every sample interval, the distance from
    /// `f(t)` to the fitted curve measured by a local closest-point search;
    /// every interval with a check beyond `tol` gets a new sample in its
    /// middle, and the fit is redone. The achieved deviation is reported; a
    /// tolerance not reached within the sample budget is an error that says
    /// how close it came.
    pub fn approximate(
        f: impl Fn(f64) -> P,
        t0: f64,
        t1: f64,
        closed: bool,
        degree: usize,
        tol: f64,
    ) -> Result<Approximation<P>, BsplineError> {
        if !(t0.is_finite() && t1.is_finite() && t1 > t0) {
            return Err(BsplineError::BadParameter);
        }
        if !(tol.is_finite() && tol > 0.0) {
            return Err(BsplineError::BadParameter);
        }
        let start = 8 * degree.max(1);
        let mut ts: Vec<f64> = (0..=start)
            .map(|k| t0 + (t1 - t0) * k as f64 / start as f64)
            .collect();
        let mut best = f64::INFINITY;
        loop {
            let pts: Vec<P> = ts.iter().map(|&t| f(t)).collect();
            let (fit_pts, s) = chord_params(&pts, closed)?;
            let curve = Bspline::interpolate_at(&fit_pts, &s, degree, closed)?;
            let mut deviation: f64 = 0.0;
            let mut split = Vec::new();
            let mut stuck = false;
            for k in 0..ts.len() - 1 {
                let (lo, hi) = (s[k.saturating_sub(1)], s[(k + 2).min(s.len() - 1)]);
                let mut worst: f64 = 0.0;
                for frac in [0.25, 0.5, 0.75] {
                    let t = ts[k] + (ts[k + 1] - ts[k]) * frac;
                    let guess = s[k] + (s[k + 1] - s[k]) * frac;
                    let q = f(t);
                    let sp = curve.refine_min(q, guess, lo, hi);
                    worst = worst.max((curve.eval(sp) - q).norm());
                }
                deviation = deviation.max(worst);
                if worst > tol {
                    // An interval already as short as the modelling
                    // tolerance cannot be split further.
                    if (pts[k + 1] - pts[k]).norm() > 4.0 * tol::LINEAR {
                        split.push(k);
                    } else {
                        stuck = true;
                    }
                }
            }
            best = best.min(deviation);
            if stuck && split.is_empty() {
                return Err(BsplineError::NotWithinTolerance { deviation: best });
            }
            if split.is_empty() {
                return Ok(Approximation {
                    curve,
                    samples: ts,
                    deviation,
                });
            }
            if ts.len() + split.len() > MAX_SAMPLES {
                return Err(BsplineError::NotWithinTolerance { deviation: best });
            }
            let mut next = Vec::with_capacity(ts.len() + split.len());
            let mut it = split.iter().peekable();
            for k in 0..ts.len() {
                next.push(ts[k]);
                if it.peek() == Some(&&k) {
                    it.next();
                    next.push(0.5 * (ts[k] + ts[k + 1]));
                }
            }
            ts = next;
        }
    }
}

/// Chord-length parameters over `[0, 1]` for `pts` (closed: the last point
/// repeats the first and is dropped from the returned points; the parameter
/// list keeps its entry, 1).
pub(crate) fn chord_params<P: Vector>(
    pts: &[P],
    closed: bool,
) -> Result<(Vec<P>, Vec<f64>), BsplineError> {
    let (u, _) = params(pts, Parametrization::ChordLength)?;
    let mut pts = pts.to_vec();
    if closed {
        pts.pop();
    }
    Ok((pts, u))
}
