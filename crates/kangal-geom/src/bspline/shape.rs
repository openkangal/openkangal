// SPDX-License-Identifier: AGPL-3.0-or-later
//! Freeform shape tools on B-spline curves and surfaces
//! (docs/design/freeform-core.md §2): knot removal, degree reduction,
//! constrained refit (Rebuild), curve-end matching (G0–G3) and curvature comb
//! samples. Matching of surfaces is in `match_surface.rs`, the query how two
//! curve ends or two faces continue each other in `continuity.rs`.
//!
//! Written from the published mathematics: Tiller's knot removal (Piegl &
//! Tiller, *The NURBS Book*, §5.4), the derivatives of the B-spline basis
//! (ibid. §2.3) and of rational curves (§4.3), least squares with pinned
//! control points, and Hoschek's parameter correction.
//!
//! Every routine returns a result within its stated tolerance or a
//! [`ShapeError`]; none panics on NaN, empty or degenerate input. Deviations
//! are measured on dense samples (several per knot span), so a bound holds at
//! the samples and, between them, up to the sampling.

use super::continuity::curvature_vector;
use super::refine::{find_span, solve};
use super::{
    BsplineCurve, BsplineCurve2, BsplineError, BsplineSurface, SurfaceError, H, MAX_DEGREE,
    MAX_FIT_COUNT,
};
use glam::{DVec2, DVec3};

/// Below this curvature (1/mm, a radius of 1 km) two curvatures compare
/// absolutely: the relative curvature deviation divides by at least this.
pub const CURVATURE_FLOOR: f64 = 1e-6;

/// Rates of curvature (1/mm²) below this compare absolutely: a change of
/// [`CURVATURE_FLOOR`] over a metre.
pub const RATE_FLOOR: f64 = 1e-9;

/// Rebuild's parameter-correction rounds (Hoschek): after each fit every
/// sample's parameter moves to its nearest point on the fitted curve.
const CORRECTION_ROUNDS: usize = 4;

/// The highest continuity order `match_curve_end` makes (G3).
pub const MAX_CURVE_ORDER: usize = 3;

/// The highest continuity order `match_surface_edge` makes (G3).
pub const MAX_SURFACE_ORDER: usize = 3;

/// Why a shape operation was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum ShapeError {
    /// An input value (point, parameter, bound) is NaN or infinite.
    NotFinite,
    /// A bound or tolerance is negative.
    BadTolerance,
    /// The operation works on non-rational input only.
    Rational,
    /// The operation does not take a periodic surface.
    Periodic,
    /// A degree outside `1..=MAX_DEGREE`, or one too low for the request
    /// (a curvature pin needs degree 2).
    BadDegree { degree: usize },
    /// Too few control points (or too many) for the request.
    BadCount {
        count: usize,
        min: usize,
        max: usize,
    },
    /// A continuity order above what the routine makes.
    BadOrder { order: usize, max: usize },
    /// The target has no tangent (a zero first derivative) where one is
    /// needed.
    DegenerateTarget,
    /// The input is degenerate: a curve or edge collapsed to a point, a zero
    /// tangent where one is needed.
    Degenerate,
    /// The result cannot meet the bound; the best deviation reached.
    NotWithinTolerance { deviation: f64 },
    /// The fitting system is singular (the samples do not cover the spans).
    Singular,
    /// A surface has no normal at edge parameter `at` (it is degenerate
    /// there): the continuity across the edge is undefined.
    UndefinedNormal { at: f64 },
    /// A curve operation underneath failed.
    Spline(BsplineError),
    /// A surface operation underneath failed.
    Surface(SurfaceError),
}

impl std::fmt::Display for ShapeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShapeError::NotFinite => write!(f, "a value is not finite"),
            ShapeError::BadTolerance => write!(f, "the bound is negative"),
            ShapeError::Rational => write!(f, "rational input is not supported here"),
            ShapeError::Periodic => write!(f, "periodic surfaces are not supported here"),
            ShapeError::BadDegree { degree } => write!(f, "degree {degree} is not usable here"),
            ShapeError::BadCount { count, min, max } => {
                write!(f, "{count} control points, {min}..={max} needed")
            }
            ShapeError::BadOrder { order, max } => {
                write!(f, "continuity order G{order} is above G{max}")
            }
            ShapeError::DegenerateTarget => write!(f, "the target has no tangent"),
            ShapeError::Degenerate => write!(f, "the input is degenerate"),
            ShapeError::NotWithinTolerance { deviation } => {
                write!(f, "the bound cannot be met (best deviation {deviation:e})")
            }
            ShapeError::Singular => write!(f, "the fitting system is singular"),
            ShapeError::UndefinedNormal { at } => write!(
                f,
                "a surface has no normal at edge parameter {at}; the continuity is undefined"
            ),
            ShapeError::Spline(e) => write!(f, "{e}"),
            ShapeError::Surface(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ShapeError {}

impl From<BsplineError> for ShapeError {
    fn from(e: BsplineError) -> Self {
        ShapeError::Spline(e)
    }
}

impl From<SurfaceError> for ShapeError {
    fn from(e: SurfaceError) -> Self {
        ShapeError::Surface(e)
    }
}

/// Which end of a curve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurveEnd {
    Start,
    End,
}

/// Which iso-boundary of a surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    UMin,
    UMax,
    VMin,
    VMax,
}

/// A curve's point and first three derivatives at one parameter: the target
/// of [`match_curve_end`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jet {
    pub point: DVec3,
    pub d1: DVec3,
    pub d2: DVec3,
    pub d3: DVec3,
}

impl Jet {
    /// The jet of `curve` at `t` (brought into the domain). Exact, rational
    /// curves included.
    pub fn of_curve(curve: &BsplineCurve, t: f64) -> Result<Jet, ShapeError> {
        if !t.is_finite() {
            return Err(ShapeError::NotFinite);
        }
        let d = curve_derivatives(curve, curve.normalize(t), 3);
        Ok(Jet {
            point: d[0],
            d1: d[1],
            d2: d[2],
            d3: d[3],
        })
    }

    /// The jet of `curve` at its `end`, oriented away from the curve: the
    /// first derivative points out of the curve through that end (at the
    /// start the parameter is reversed: odd derivatives change sign). This
    /// is the jet a curve continuing `curve` past `end` must take, the target
    /// of [`match_curve_end_oriented`].
    pub fn leaving(curve: &BsplineCurve, end: CurveEnd) -> Result<Jet, ShapeError> {
        let [a, b] = curve.domain();
        Ok(match end {
            CurveEnd::End => Jet::of_curve(curve, b)?,
            CurveEnd::Start => Jet::of_curve(curve, a)?.reversed(),
        })
    }

    /// The same jet under the reversed parameter `t -> -t`: odd derivatives
    /// change sign.
    pub fn reversed(&self) -> Jet {
        Jet {
            point: self.point,
            d1: -self.d1,
            d2: self.d2,
            d3: -self.d3,
        }
    }

    /// Derivative `k` (0 = the point) for `k <= 3`.
    pub fn derivative(&self, k: usize) -> DVec3 {
        match k {
            0 => self.point,
            1 => self.d1,
            2 => self.d2,
            _ => self.d3,
        }
    }

    fn finite(&self) -> bool {
        (0..4).all(|k| self.derivative(k).is_finite())
    }
}

/// A result with the number of knots removed and its deviation from the
/// input.
#[derive(Clone, Debug)]
pub struct KnotRemoval<T> {
    pub result: T,
    pub removed: usize,
    pub deviation: f64,
}

/// A fitted result with its maximum deviation from the input.
#[derive(Clone, Debug)]
pub struct Fitted<T> {
    pub result: T,
    pub deviation: f64,
}

/// What a Rebuild pins at one end of a curve. Each level includes the ones
/// before it: a tangent pin also pins the position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndPin {
    Free,
    Position,
    /// The position and the first derivative.
    Tangent,
    /// The position and the first and second derivatives (end curvature).
    Curvature,
}

impl EndPin {
    /// How many end control points the pin fixes.
    pub(super) fn fixed(self) -> usize {
        match self {
            EndPin::Free => 0,
            EndPin::Position => 1,
            EndPin::Tangent => 2,
            EndPin::Curvature => 3,
        }
    }
}

/// One deviation of a continuity query and the parameter where it is
/// largest.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Deviation {
    pub value: f64,
    pub at: f64,
}

/// The result of a continuity query: the largest position gap (G0), the
/// largest angle between tangents or normals in radians (G1), and the
/// largest relative curvature deviation `|κ1 − κ2| / max(|κ1|, |κ2|)` (G2,
/// below [`CURVATURE_FLOOR`] the curvatures compare absolutely), and that of
/// the rate at which the curvature changes along the way over the junction
/// (G3).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Continuity {
    pub gap: Deviation,
    pub angle: Deviation,
    pub curvature: Deviation,
    /// `|r1 − r2|` over the largest of `|r1|`, `|r2|`, `κ1²`, `κ2²` and
    /// [`RATE_FLOOR`]: the square of a curvature is what its rate is measured
    /// by, so a tube, whose rate is nothing, compares too. `None`: not read (a
    /// result kept before this was).
    pub rate: Option<Deviation>,
}

/// How [`edge_continuity`] finds the edge on a face's surface.
#[derive(Clone, Copy, Debug)]
pub enum EdgeUv<'a> {
    /// The edge's pcurve on the surface, over a domain mapped linearly onto
    /// the edge curve's.
    Pcurve(&'a BsplineCurve2),
    /// Each edge point projected onto the surface.
    Project,
}

/// One curvature comb sample: the point, the unit principal normal (zero
/// where the curve is straight) and the curvature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombSample {
    pub t: f64,
    pub point: DVec3,
    pub normal: DVec3,
    pub curvature: f64,
}

// ---------------------------------------------------------------------------
// Basis and curve derivatives
// ---------------------------------------------------------------------------

/// The first control point that counts at `t` of a clamped knot vector and,
/// for every derivative up to `ders`, the `degree + 1` values from it on.
pub fn basis_at(knots: &[f64], degree: usize, t: f64, ders: usize) -> (usize, Vec<Vec<f64>>) {
    let span = find_span(knots, degree, knots.len() - degree - 1, t);
    (span - degree, basis_ders_n(knots, degree, span, t, ders))
}

/// The basis functions of span `span` and their derivatives up to `n` at
/// `t`: `out[k][r]` is the `k`-th derivative of `N_{span − p + r, p}`
/// (The NURBS Book A2.3). Derivatives above `p` are zero.
pub(crate) fn basis_ders_n(
    knots: &[f64],
    p: usize,
    span: usize,
    t: f64,
    n: usize,
) -> Vec<Vec<f64>> {
    let nd = n.min(p);
    let mut ndu = vec![vec![0.0; p + 1]; p + 1];
    let mut left = vec![0.0; p + 1];
    let mut right = vec![0.0; p + 1];
    ndu[0][0] = 1.0;
    for j in 1..=p {
        left[j] = t - knots[span + 1 - j];
        right[j] = knots[span + j] - t;
        let mut saved = 0.0;
        for r in 0..j {
            ndu[j][r] = right[r + 1] + left[j - r];
            let temp = ndu[r][j - 1] / ndu[j][r];
            ndu[r][j] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        ndu[j][j] = saved;
    }
    let mut ders = vec![vec![0.0; p + 1]; n + 1];
    for j in 0..=p {
        ders[0][j] = ndu[j][p];
    }
    let mut a = [vec![0.0; p + 1], vec![0.0; p + 1]];
    for r in 0..=p {
        let (mut s1, mut s2) = (0usize, 1usize);
        a[0][0] = 1.0;
        for k in 1..=nd {
            let mut d = 0.0;
            let rk = r as isize - k as isize;
            let pk = p - k;
            if rk >= 0 {
                a[s2][0] = a[s1][0] / ndu[pk + 1][rk as usize];
                d = a[s2][0] * ndu[rk as usize][pk];
            }
            let j1 = if rk >= -1 { 1 } else { (-rk) as usize };
            let j2 = if r as isize - 1 <= pk as isize {
                k - 1
            } else {
                p - r
            };
            for j in j1..=j2 {
                let idx = (rk + j as isize) as usize;
                a[s2][j] = (a[s1][j] - a[s1][j - 1]) / ndu[pk + 1][idx];
                d += a[s2][j] * ndu[idx][pk];
            }
            if r <= pk {
                a[s2][k] = -a[s1][k - 1] / ndu[pk + 1][r];
                d += a[s2][k] * ndu[r][pk];
            }
            ders[k][r] = d;
            std::mem::swap(&mut s1, &mut s2);
        }
    }
    let mut f = p as f64;
    for (k, row) in ders.iter_mut().enumerate().take(nd + 1).skip(1) {
        for v in row.iter_mut() {
            *v *= f;
        }
        f *= (p - k) as f64;
    }
    ders
}

fn binom(n: usize, k: usize) -> f64 {
    (0..k).fold(1.0, |acc, i| acc * (n - i) as f64 / (i + 1) as f64)
}

/// The point and the derivatives up to `n` of `curve` at `t` (in its
/// domain), rational curves included (The NURBS Book A4.2).
pub fn curve_derivatives(curve: &BsplineCurve, t: f64, n: usize) -> Vec<DVec3> {
    let c = curve.to_clamped();
    let p = c.degree();
    let knots = c.knots();
    let pts = c.points();
    let span = find_span(knots, p, pts.len(), t);
    let b = basis_ders_n(knots, p, span, t, n);
    let mut a = vec![DVec3::ZERO; n + 1];
    let mut w = vec![0.0; n + 1];
    for k in 0..=n {
        for r in 0..=p {
            let i = span - p + r;
            let wi = c.weight(i);
            a[k] += pts[i] * (wi * b[k][r]);
            w[k] += wi * b[k][r];
        }
    }
    let mut out = vec![DVec3::ZERO; n + 1];
    for k in 0..=n {
        let mut v = a[k];
        for i in 1..=k {
            v -= out[k - i] * (binom(k, i) * w[i]);
        }
        out[k] = v / w[0];
    }
    out
}

// ---------------------------------------------------------------------------
// Sampling and checks
// ---------------------------------------------------------------------------

fn check_bound(bound: f64) -> Result<(), ShapeError> {
    if !bound.is_finite() {
        Err(ShapeError::NotFinite)
    } else if bound < 0.0 {
        Err(ShapeError::BadTolerance)
    } else {
        Ok(())
    }
}

/// `per` evenly spaced parameters in each interval of `breaks`, and the last
/// break.
fn span_samples(breaks: &[f64], per: usize) -> Vec<f64> {
    let per = per.max(1);
    let mut out = Vec::with_capacity(breaks.len() * per + 1);
    for w in breaks.windows(2) {
        for k in 0..per {
            out.push(w[0] + (w[1] - w[0]) * k as f64 / per as f64);
        }
    }
    if let Some(&last) = breaks.last() {
        out.push(last);
    }
    out
}

/// The distinct knots of a clamped direction inside and at the ends of its
/// domain.
fn knot_breaks(knots: &[f64], p: usize, n: usize) -> Vec<f64> {
    let (a, b) = (knots[p], knots[n]);
    let mut out = vec![a];
    for &k in &knots[p + 1..n] {
        if k > *out.last().unwrap_or(&a) && k < b {
            out.push(k);
        }
    }
    out.push(b);
    out
}

pub(super) fn uniform(a: f64, b: f64, count: usize) -> Vec<f64> {
    let count = count.max(2);
    (0..count)
        .map(|k| {
            if k + 1 == count {
                b
            } else {
                a + (b - a) * k as f64 / (count - 1) as f64
            }
        })
        .collect()
}

/// A clamped uniform knot vector of `count` control points over `[a, b]`.
fn uniform_knots(degree: usize, count: usize, a: f64, b: f64) -> Vec<f64> {
    let spans = count - degree;
    let mut k = vec![a; degree + 1];
    for i in 1..spans {
        k.push(a + (b - a) * i as f64 / spans as f64);
    }
    k.extend(std::iter::repeat_n(b, degree + 1));
    k
}

fn curve_dev(c: &BsplineCurve, ts: &[f64], refs: &[DVec3]) -> f64 {
    ts.iter()
        .zip(refs)
        .map(|(&t, &r)| c.eval(t).distance(r))
        .fold(0.0, f64::max)
}

fn grid(s: &BsplineSurface, per: usize) -> [Vec<f64>; 2] {
    let [p, q] = s.degree();
    let [nu, nv] = s.count();
    [
        span_samples(&knot_breaks(s.knots(0), p, nu), per),
        span_samples(&knot_breaks(s.knots(1), q, nv), per),
    ]
}

fn surface_dev(s: &BsplineSurface, g: &[Vec<f64>; 2], refs: &[DVec3]) -> f64 {
    let mut out = 0.0f64;
    let mut k = 0;
    for &u in &g[0] {
        for &v in &g[1] {
            let d = s.eval(DVec2::new(u, v)).distance(refs[k]);
            out = out.max(if d.is_finite() { d } else { f64::INFINITY });
            k += 1;
        }
    }
    out
}

fn surface_refs(s: &BsplineSurface, g: &[Vec<f64>; 2]) -> Vec<DVec3> {
    let mut out = Vec::with_capacity(g[0].len() * g[1].len());
    for &u in &g[0] {
        for &v in &g[1] {
            out.push(s.eval(DVec2::new(u, v)));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Homogeneous nets
// ---------------------------------------------------------------------------

pub(super) type Hom = [f64; 4];

pub(super) fn hom_of(p: DVec3, w: f64) -> Hom {
    [p.x * w, p.y * w, p.z * w, w]
}

fn curve_hom(c: &BsplineCurve) -> Vec<Hom> {
    (0..c.points().len())
        .map(|i| hom_of(c.points()[i], c.weight(i)))
        .collect()
}

fn curve_from_hom(
    p: usize,
    knots: Vec<f64>,
    hp: &[Hom],
    rational: bool,
) -> Result<BsplineCurve, ShapeError> {
    if rational && hp.iter().any(|h| !(h[3] > 0.0)) {
        return Err(ShapeError::Degenerate);
    }
    let hp: Vec<H<DVec3>> = hp.iter().map(H::from_coords).collect();
    Ok(BsplineCurve::from_hom(p, knots, &hp, rational, false)?)
}

/// The homogeneous control lines of a surface along `dir`: line `l` holds
/// the points whose other index is `l`, in order of the `dir` index.
pub(super) fn net_lines(s: &BsplineSurface, dir: usize) -> Vec<Vec<Hom>> {
    let [nu, nv] = s.count();
    let (nl, len) = if dir == 0 { (nv, nu) } else { (nu, nv) };
    (0..nl)
        .map(|l| {
            (0..len)
                .map(|i| {
                    let (a, b) = if dir == 0 { (i, l) } else { (l, i) };
                    hom_of(s.point(a, b), s.weight(a * nv + b))
                })
                .collect()
        })
        .collect()
}

/// The surface of the lines of [`net_lines`] along `dir` with the knots and
/// degree of that direction replaced.
pub(super) fn surface_from_lines(
    s: &BsplineSurface,
    dir: usize,
    degree: usize,
    knots: Vec<f64>,
    lines: &[Vec<Hom>],
) -> Result<BsplineSurface, ShapeError> {
    let rational = s.weights().is_some();
    let len = lines.first().map_or(0, |l| l.len());
    let nl = lines.len();
    let count = if dir == 0 { [len, nl] } else { [nl, len] };
    let mut pts = vec![DVec3::ZERO; count[0] * count[1]];
    let mut ws = vec![1.0; count[0] * count[1]];
    for (l, line) in lines.iter().enumerate() {
        for (i, h) in line.iter().enumerate() {
            let (a, b) = if dir == 0 { (i, l) } else { (l, i) };
            let k = a * count[1] + b;
            if rational {
                if !(h[3] > 0.0) {
                    return Err(ShapeError::Degenerate);
                }
                ws[k] = h[3];
                pts[k] = DVec3::new(h[0], h[1], h[2]) / h[3];
            } else {
                pts[k] = DVec3::new(h[0], h[1], h[2]);
            }
        }
    }
    let mut deg = s.degree();
    deg[dir] = degree;
    let mut kn = [s.knots(0).to_vec(), s.knots(1).to_vec()];
    kn[dir] = knots;
    Ok(BsplineSurface::new(
        deg,
        kn,
        count,
        pts,
        rational.then_some(ws),
    )?)
}

// ---------------------------------------------------------------------------
// 1. Knot removal
// ---------------------------------------------------------------------------

/// One removal of the knot `knots[r]` (its last occurrence) from the
/// homogeneous control polygon `hp` of degree `p` (Tiller's equations solved
/// from both ends; the one equation left over is the check, which the caller
/// does by sampling). `None` when `r` is not an inner knot.
pub(super) fn remove_once(
    knots: &[f64],
    p: usize,
    hp: &[Hom],
    r: usize,
) -> Option<(Vec<f64>, Vec<Hom>)> {
    let n = hp.len();
    if r <= p || r >= n || knots.get(r + 1).is_none_or(|&k| k == knots[r]) {
        return None;
    }
    let u = knots[r];
    let s = knots.iter().filter(|&&k| k == u).count();
    if s > p {
        return None;
    }
    let first = r - p;
    let last = r - s;
    let m = last - first;
    let alpha = |i: usize| (u - knots[i]) / (knots[i + p + 1] - knots[i]);
    let mut q = vec![[0.0; 4]; m + 2];
    q[0] = hp[first - 1];
    q[m + 1] = hp[last + 1];
    let f = m.div_ceil(2);
    for idx in 1..=f {
        let i = first + idx - 1;
        let a = alpha(i);
        for c in 0..4 {
            q[idx][c] = (hp[i][c] - (1.0 - a) * q[idx - 1][c]) / a;
        }
    }
    for idx in (f + 1..=m).rev() {
        let i = first + idx;
        let a = alpha(i);
        for c in 0..4 {
            q[idx][c] = (hp[i][c] - a * q[idx + 1][c]) / (1.0 - a);
        }
    }
    let mut out = Vec::with_capacity(n - 1);
    out.extend_from_slice(&hp[..first]);
    out.extend_from_slice(&q[1..=m]);
    out.extend_from_slice(&hp[last + 1..]);
    if out.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let mut kn = knots.to_vec();
    kn.remove(r);
    Some((kn, out))
}

/// Visits the inner knots of `knots` (`n` control points) and calls `try_at`
/// with the index of each distinct knot's last occurrence; `try_at` returns
/// the new knot vector length when it removed one, so the same knot is tried
/// again. Passes repeat until one removes nothing.
fn removal_passes(
    mut knots_len: impl FnMut() -> (Vec<f64>, usize),
    mut try_at: impl FnMut(usize) -> bool,
    p: usize,
) {
    loop {
        let mut progress = false;
        let mut r = p + 1;
        loop {
            let (knots, n) = knots_len();
            if r >= n {
                break;
            }
            let mut last = r;
            while last + 1 < n && knots[last + 1] == knots[r] {
                last += 1;
            }
            if try_at(last) {
                progress = true;
            } else {
                r = last + 1;
            }
        }
        if !progress {
            break;
        }
    }
}

/// `curve` with as many inner knots removed as keep it within `bound` of
/// the input (each knot tried repeatedly, passes repeated until none goes;
/// the deviation is measured against the input, never accumulated). A bound
/// of 0 removes nothing. Periodic curves are opened first (the result is
/// clamped); rational curves are handled in homogeneous coordinates.
pub fn remove_knots(
    curve: &BsplineCurve,
    bound: f64,
) -> Result<KnotRemoval<BsplineCurve>, ShapeError> {
    check_bound(bound)?;
    let c = curve.to_clamped();
    if bound == 0.0 {
        return Ok(KnotRemoval {
            result: c,
            removed: 0,
            deviation: 0.0,
        });
    }
    let p = c.degree();
    let rational = c.is_rational();
    let ts = span_samples(&c.breaks(), 4 * (p + 1));
    let refs: Vec<DVec3> = ts.iter().map(|&t| c.eval(t)).collect();
    let cur = std::cell::RefCell::new((c.clone(), 0usize, 0.0f64));
    removal_passes(
        || {
            let b = cur.borrow();
            (b.0.knots().to_vec(), b.0.points().len())
        },
        |r| {
            let mut b = cur.borrow_mut();
            let Some((kn, hp)) = remove_once(b.0.knots(), p, &curve_hom(&b.0), r) else {
                return false;
            };
            let Ok(cand) = curve_from_hom(p, kn, &hp, rational) else {
                return false;
            };
            let d = curve_dev(&cand, &ts, &refs);
            if d <= bound {
                *b = (cand, b.1 + 1, d);
                true
            } else {
                false
            }
        },
        p,
    );
    let (result, removed, deviation) = cur.into_inner();
    Ok(KnotRemoval {
        result,
        removed,
        deviation,
    })
}

/// `surface` with as many inner knots of direction `dir` (0 = u, 1 = v)
/// removed as keep it within `bound` of the input, like [`remove_knots`]: a
/// knot goes from every control line at once. Periodic surfaces are refused.
pub fn remove_surface_knots(
    surface: &BsplineSurface,
    dir: usize,
    bound: f64,
) -> Result<KnotRemoval<BsplineSurface>, ShapeError> {
    check_bound(bound)?;
    if dir > 1 {
        return Err(ShapeError::BadOrder { order: dir, max: 1 });
    }
    if surface.periodic().iter().any(|&b| b) {
        return Err(ShapeError::Periodic);
    }
    if bound == 0.0 {
        return Ok(KnotRemoval {
            result: surface.clone(),
            removed: 0,
            deviation: 0.0,
        });
    }
    let p = surface.degree()[dir];
    let g = grid(surface, 4 * (p + 1).max(surface.degree()[1 - dir] + 1));
    let refs = surface_refs(surface, &g);
    let cur = std::cell::RefCell::new((surface.clone(), 0usize, 0.0f64));
    removal_passes(
        || {
            let b = cur.borrow();
            (b.0.knots(dir).to_vec(), b.0.count()[dir])
        },
        |r| {
            let mut b = cur.borrow_mut();
            let knots = b.0.knots(dir).to_vec();
            let mut new_knots = None;
            let mut lines = Vec::new();
            for line in net_lines(&b.0, dir) {
                let Some((kn, hp)) = remove_once(&knots, p, &line, r) else {
                    return false;
                };
                new_knots = Some(kn);
                lines.push(hp);
            }
            let Some(kn) = new_knots else {
                return false;
            };
            let Ok(cand) = surface_from_lines(&b.0, dir, p, kn, &lines) else {
                return false;
            };
            let d = surface_dev(&cand, &g, &refs);
            if d <= bound {
                *b = (cand, b.1 + 1, d);
                true
            } else {
                false
            }
        },
        p,
    );
    let (result, removed, deviation) = cur.into_inner();
    Ok(KnotRemoval {
        result,
        removed,
        deviation,
    })
}

// ---------------------------------------------------------------------------
// Least squares with pinned control points
// ---------------------------------------------------------------------------

/// The control points of degree `p` over `knots` (`n` of them) nearest, in
/// least squares, to `values` at `params`, with the points of `fixed` held.
fn lsq(
    knots: &[f64],
    p: usize,
    n: usize,
    params: &[f64],
    values: &[DVec3],
    fixed: &[Option<DVec3>],
) -> Result<Vec<DVec3>, ShapeError> {
    let mut index = vec![usize::MAX; n];
    let mut m = 0;
    for i in 0..n {
        if fixed[i].is_none() {
            index[i] = m;
            m += 1;
        }
    }
    let mut out: Vec<DVec3> = fixed.iter().map(|f| f.unwrap_or(DVec3::ZERO)).collect();
    if m == 0 {
        return Ok(out);
    }
    let mut a = vec![vec![0.0; m]; m];
    let mut rhs = vec![[0.0; 4]; m];
    for (&t, &x) in params.iter().zip(values) {
        let span = find_span(knots, p, n, t);
        let b = &basis_ders_n(knots, p, span, t, 0)[0];
        let mut r = x;
        for (k, &bk) in b.iter().enumerate() {
            if let Some(f) = fixed[span - p + k] {
                r -= f * bk;
            }
        }
        for (k, &bk) in b.iter().enumerate() {
            let ik = index[span - p + k];
            if ik == usize::MAX {
                continue;
            }
            for (l, &bl) in b.iter().enumerate() {
                let il = index[span - p + l];
                if il != usize::MAX {
                    a[ik][il] += bk * bl;
                }
            }
            rhs[ik][0] += bk * r.x;
            rhs[ik][1] += bk * r.y;
            rhs[ik][2] += bk * r.z;
        }
    }
    let sol = solve(a, rhs).map_err(|_| ShapeError::Singular)?;
    for i in 0..n {
        if index[i] != usize::MAX {
            let s = sol[index[i]];
            out[i] = DVec3::new(s[0], s[1], s[2]);
        }
    }
    if out.iter().any(|v| !v.is_finite()) {
        return Err(ShapeError::Singular);
    }
    Ok(out)
}

/// The end control points of degree `p` over `knots` (`n` points) that give
/// the curve the derivatives `ders` (point first) at its start, or at its end
/// when `at_end`: `(index, point)` pairs, solved one derivative at a time
/// from the clamped end (derivative `k` there involves only the first
/// `k + 1` points).
pub(super) fn end_points(
    knots: &[f64],
    p: usize,
    n: usize,
    at_end: bool,
    ders: &[DVec3],
) -> Vec<(usize, DVec3)> {
    let order = ders.len() - 1;
    let t = if at_end { knots[n] } else { knots[p] };
    let span = find_span(knots, p, n, t);
    let b = basis_ders_n(knots, p, span, t, order);
    // Index of the k-th point from the end, its basis column.
    let idx = |k: usize| if at_end { n - 1 - k } else { k };
    let col = |k: usize| idx(k) + p - span;
    let mut out: Vec<(usize, DVec3)> = Vec::with_capacity(order + 1);
    for (k, &d) in ders.iter().enumerate() {
        let mut v = d;
        for (i, &(_, q)) in out.iter().enumerate() {
            v -= q * b[k][col(i)];
        }
        out.push((idx(k), v / b[k][col(k)]));
    }
    out
}

// ---------------------------------------------------------------------------
// 2. Degree reduction
// ---------------------------------------------------------------------------

/// The knot vector of degree `p − times` with the breaks of `knots` (degree
/// `p`, `n` points), each inner break's multiplicity lowered by `times`
/// (at least 1), so the reduced space holds the input's continuity class.
fn reduced_knots(knots: &[f64], p: usize, n: usize, times: usize) -> Vec<f64> {
    let q = p - times;
    let (a, b) = (knots[p], knots[n]);
    let mut out = vec![a; q + 1];
    let mut i = p + 1;
    while i < n {
        let k = knots[i];
        let mut m: usize = 0;
        while i < n && knots[i] == k {
            m += 1;
            i += 1;
        }
        out.extend(std::iter::repeat_n(k, m.saturating_sub(times).max(1)));
    }
    out.extend(std::iter::repeat_n(b, q + 1));
    out
}

/// `curve` lowered by `times` degrees within `bound`: a least-squares fit in
/// the lower space with the same breaks (inner multiplicities lowered by
/// `times`), the end points held. Refused with the deviation reached when it
/// is above `bound`. Rational and periodic input gives a clamped,
/// non-rational result.
pub fn reduce_degree(
    curve: &BsplineCurve,
    times: usize,
    bound: f64,
) -> Result<Fitted<BsplineCurve>, ShapeError> {
    check_bound(bound)?;
    let c = curve.to_clamped();
    if times == 0 {
        return Ok(Fitted {
            result: c,
            deviation: 0.0,
        });
    }
    let p = c.degree();
    if times >= p {
        return Err(ShapeError::BadDegree { degree: 0 });
    }
    let q = p - times;
    let n = c.points().len();
    let knots = reduced_knots(c.knots(), p, n, times);
    let m = knots.len() - q - 1;
    let breaks = c.breaks();
    let ts = span_samples(&breaks, 3 * (p + 1));
    let xs: Vec<DVec3> = ts.iter().map(|&t| c.eval(t)).collect();
    let mut fixed = vec![None; m];
    fixed[0] = Some(c.start());
    fixed[m - 1] = Some(c.end());
    let pts = lsq(&knots, q, m, &ts, &xs, &fixed)?;
    let result = BsplineCurve::new(q, knots, pts, None)?;
    let check = span_samples(&breaks, 8 * (p + 1));
    let refs: Vec<DVec3> = check.iter().map(|&t| c.eval(t)).collect();
    let deviation = curve_dev(&result, &check, &refs);
    if deviation <= bound {
        Ok(Fitted { result, deviation })
    } else {
        Err(ShapeError::NotWithinTolerance { deviation })
    }
}

/// `surface` lowered by `times` degrees in direction `dir` within `bound`,
/// like [`reduce_degree`] on every control line at once (the surface's
/// deviation is bounded by its lines'; it is measured on the surface).
/// Rational and periodic surfaces are refused.
pub fn reduce_surface_degree(
    surface: &BsplineSurface,
    dir: usize,
    times: usize,
    bound: f64,
) -> Result<Fitted<BsplineSurface>, ShapeError> {
    check_bound(bound)?;
    if dir > 1 {
        return Err(ShapeError::BadOrder { order: dir, max: 1 });
    }
    if surface.weights().is_some() {
        return Err(ShapeError::Rational);
    }
    if surface.periodic().iter().any(|&b| b) {
        return Err(ShapeError::Periodic);
    }
    if times == 0 {
        return Ok(Fitted {
            result: surface.clone(),
            deviation: 0.0,
        });
    }
    let p = surface.degree()[dir];
    if times >= p {
        return Err(ShapeError::BadDegree { degree: 0 });
    }
    let q = p - times;
    let n = surface.count()[dir];
    let src = surface.knots(dir).to_vec();
    let knots = reduced_knots(&src, p, n, times);
    let m = knots.len() - q - 1;
    let ts = span_samples(&knot_breaks(&src, p, n), 3 * (p + 1));
    let mut lines = Vec::new();
    for line in net_lines(surface, dir) {
        let pts: Vec<DVec3> = line.iter().map(|h| DVec3::new(h[0], h[1], h[2])).collect();
        let c = BsplineCurve::new(p, src.clone(), pts, None)?;
        let xs: Vec<DVec3> = ts.iter().map(|&t| c.eval(t)).collect();
        let mut fixed = vec![None; m];
        fixed[0] = Some(c.start());
        fixed[m - 1] = Some(c.end());
        let fit = lsq(&knots, q, m, &ts, &xs, &fixed)?;
        lines.push(fit.iter().map(|&v| hom_of(v, 1.0)).collect::<Vec<_>>());
    }
    let result = surface_from_lines(surface, dir, q, knots, &lines)?;
    let g = grid(surface, 6 * (p + 1));
    let refs = surface_refs(surface, &g);
    let deviation = surface_dev(&result, &g, &refs);
    if deviation <= bound {
        Ok(Fitted { result, deviation })
    } else {
        Err(ShapeError::NotWithinTolerance { deviation })
    }
}

// ---------------------------------------------------------------------------
// 3. Rebuild
// ---------------------------------------------------------------------------

fn check_degree_count(degree: usize, count: usize, min: usize) -> Result<(), ShapeError> {
    if degree == 0 || degree > MAX_DEGREE {
        return Err(ShapeError::BadDegree { degree });
    }
    let min = min.max(degree + 1);
    if count < min || count > MAX_FIT_COUNT {
        return Err(ShapeError::BadCount {
            count,
            min,
            max: MAX_FIT_COUNT,
        });
    }
    Ok(())
}

/// One damped Newton step of the nearest-point condition
/// `(C(t) − x)·C'(t) = 0` from `t`, kept in `[a, b]`.
fn newton_param(c: &BsplineCurve, x: DVec3, t: f64, [a, b]: [f64; 2]) -> f64 {
    let [p, d1, d2] = c.ders(t);
    let r = p - x;
    let f = r.dot(d1);
    let df = d1.dot(d1) + r.dot(d2);
    let df = if df > 0.0 { df } else { d1.dot(d1) };
    if !(df > 0.0) || !f.is_finite() {
        return t;
    }
    (t - f / df).clamp(a, b)
}

/// Rebuild: `curve` refit to `count` control points of degree `degree` over
/// a uniform knot vector on the same domain, with `pins[0]` at the start and
/// `pins[1]` at the end (a tangent or curvature pin holds the input's
/// derivatives there exactly). A least-squares fit to dense samples,
/// improved by parameter correction. Returns the result and its maximum
/// distance from the input (both ways, nearest points on dense samples):
/// the best deviation the count and degree reach, never refused for it.
pub fn rebuild_curve(
    curve: &BsplineCurve,
    count: usize,
    degree: usize,
    pins: [EndPin; 2],
) -> Result<Fitted<BsplineCurve>, ShapeError> {
    let need = pins[0].fixed() + pins[1].fixed();
    check_degree_count(degree, count, need)?;
    if pins.contains(&EndPin::Curvature) && degree < 2 {
        return Err(ShapeError::BadDegree { degree });
    }
    let c = curve.to_clamped();
    let [a, b] = c.domain();
    let knots = uniform_knots(degree, count, a, b);
    let mut fixed = vec![None; count];
    for (e, pin) in pins.iter().enumerate() {
        let k = pin.fixed();
        if k == 0 {
            continue;
        }
        let at = if e == 0 { a } else { b };
        let ders = &curve_derivatives(&c, at, k - 1)[..k];
        if ders.iter().any(|d| !d.is_finite()) {
            return Err(ShapeError::NotFinite);
        }
        for (i, q) in end_points(&knots, degree, count, e == 1, ders) {
            fixed[i] = Some(q);
        }
    }
    let samples = (8 * count).max(64).max(c.breaks().len() * 4);
    let mut ts = uniform(a, b, samples);
    let xs: Vec<DVec3> = ts.iter().map(|&t| c.eval(t)).collect();
    // Each round is judged by its largest sample residual at the parameters
    // it was fitted with; a correction round can make things worse (a
    // parameter jumping to another branch), so the best round is kept, not
    // the last.
    let mut best: Option<(f64, BsplineCurve)> = None;
    for round in 0..CORRECTION_ROUNDS {
        let pts = match lsq(&knots, degree, count, &ts, &xs, &fixed) {
            Ok(p) => p,
            Err(e) if round == 0 => return Err(e),
            Err(_) => break,
        };
        let fit = BsplineCurve::new(degree, knots.clone(), pts, None)?;
        let residual = ts
            .iter()
            .zip(&xs)
            .map(|(&t, &x)| fit.eval(t).distance(x))
            .fold(
                0.0,
                |m: f64, d| if d.is_nan() { f64::INFINITY } else { m.max(d) },
            );
        let last = ts.len() - 1;
        for (j, t) in ts.iter_mut().enumerate().take(last).skip(1) {
            let mut s = *t;
            for _ in 0..2 {
                s = newton_param(&fit, xs[j], s, [a, b]);
            }
            *t = s;
        }
        if best.as_ref().is_none_or(|b| residual < b.0) {
            best = Some((residual, fit));
        }
    }
    let (_, result) = best.ok_or(ShapeError::Singular)?;
    let deviation = two_way_dev(&c, &result, samples * 2);
    Ok(Fitted { result, deviation })
}

/// The larger of the two one-way distances between `a` and `b` (nearest
/// points from `n` samples of each).
fn two_way_dev(a: &BsplineCurve, b: &BsplineCurve, n: usize) -> f64 {
    let one = |from: &BsplineCurve, to: &BsplineCurve| {
        let [t0, t1] = from.domain();
        uniform(t0, t1, n)
            .into_iter()
            .map(|t| {
                let x = from.eval(t);
                let (_, y) = to.closest(x);
                x.distance(y)
            })
            .fold(0.0, f64::max)
    };
    one(a, b).max(one(b, a))
}

/// Rebuild: `surface` refit to `count` control points per direction of
/// degrees `degree` over uniform knot vectors on the same domain. A
/// least-squares fit to a dense grid of samples (one direction, then the
/// other). With `pin_boundary` the corners are held and each boundary of the
/// result is the fit of the input's boundary. Returns the result and its
/// maximum distance from the input at equal parameters (an upper bound of the
/// geometric distance).
pub fn rebuild_surface(
    surface: &BsplineSurface,
    count: [usize; 2],
    degree: [usize; 2],
    pin_boundary: bool,
) -> Result<Fitted<BsplineSurface>, ShapeError> {
    for d in 0..2 {
        check_degree_count(degree[d], count[d], 2)?;
    }
    let dom = surface.domain();
    let knots = [
        uniform_knots(degree[0], count[0], dom[0][0], dom[0][1]),
        uniform_knots(degree[1], count[1], dom[1][0], dom[1][1]),
    ];
    let us = uniform(dom[0][0], dom[0][1], (6 * count[0]).max(32));
    let vs = uniform(dom[1][0], dom[1][1], (6 * count[1]).max(32));
    let x: Vec<Vec<DVec3>> = us
        .iter()
        .map(|&u| vs.iter().map(|&v| surface.eval(DVec2::new(u, v))).collect())
        .collect();
    if x.iter().flatten().any(|p| !p.is_finite()) {
        return Err(ShapeError::NotFinite);
    }
    let (nu, nv) = (count[0], count[1]);
    // Pass 1, along u for each sample row v_l: r[l][i].
    let mut r: Vec<Vec<DVec3>> = Vec::with_capacity(vs.len());
    for l in 0..vs.len() {
        let col: Vec<DVec3> = (0..us.len()).map(|k| x[k][l]).collect();
        let mut fixed = vec![None; nu];
        if pin_boundary {
            fixed[0] = Some(col[0]);
            fixed[nu - 1] = Some(col[col.len() - 1]);
        }
        r.push(lsq(&knots[0], degree[0], nu, &us, &col, &fixed)?);
    }
    // Pass 2, along v for each control index i.
    let mut pts = vec![DVec3::ZERO; nu * nv];
    for i in 0..nu {
        let vals: Vec<DVec3> = r.iter().map(|row| row[i]).collect();
        let mut fixed = vec![None; nv];
        if pin_boundary {
            fixed[0] = Some(vals[0]);
            fixed[nv - 1] = Some(vals[vals.len() - 1]);
        }
        let line = lsq(&knots[1], degree[1], nv, &vs, &vals, &fixed)?;
        pts[i * nv..(i + 1) * nv].copy_from_slice(&line);
    }
    let result = BsplineSurface::new(degree, knots, count, pts, None)?;
    let g = [
        uniform(dom[0][0], dom[0][1], us.len() * 2 + 1),
        uniform(dom[1][0], dom[1][1], vs.len() * 2 + 1),
    ];
    let refs = surface_refs(surface, &g);
    let deviation = surface_dev(&result, &g, &refs);
    Ok(Fitted { result, deviation })
}

// ---------------------------------------------------------------------------
// 4. Curve match
// ---------------------------------------------------------------------------

/// Midpoints of every knot span of `c`.
pub(super) fn span_mids(breaks: &[f64]) -> Vec<f64> {
    breaks.windows(2).map(|w| 0.5 * (w[0] + w[1])).collect()
}

pub(super) fn polygon_length(pts: &[DVec3]) -> f64 {
    pts.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// `curve` with its `end` made to meet `target` with continuity `order`
/// (0..=3, G0–G3). The degree is raised to `order` and knots are inserted
/// (span midpoints) until there are `order + 1` control points to move, or
/// `2·(order + 1)` with `keep_other`, which leaves the other end's position
/// and derivatives up to `order` unchanged. Then the first `order + 1`
/// control points from `end` are set so the curve's derivatives there are
/// `λᵏ·Dₖ`: `Dₖ` the target's, oriented so its tangent agrees with the
/// curve's at that end (pointing into the curve at the start, out of it at
/// the end), and `λ` keeping the curve's own end speed — the target's
/// derivatives under a linear reparametrisation, which is Gᵏ (and Cᵏ in that
/// parameter). Rational curves are refused.
///
/// The orientation is guessed from the curve's own tangent, so where the
/// curve leaves at 90° or more from where it should go it folds back into a
/// cusp. Prefer [`match_curve_to`] (target curve and end) or
/// [`match_curve_end_oriented`] (an oriented jet), which never guess.
pub fn match_curve_end(
    curve: &BsplineCurve,
    end: CurveEnd,
    target: &Jet,
    order: usize,
    keep_other: bool,
) -> Result<BsplineCurve, ShapeError> {
    let mut c = curve.to_clamped();
    if end == CurveEnd::End {
        c = c.reversed();
    }
    let [a, _] = c.domain();
    let oriented = if target.d1.dot(c.d1(a)) < 0.0 {
        target.reversed()
    } else {
        *target
    };
    match_curve_end_oriented(curve, end, &oriented, order, keep_other)
}

/// `curve`'s `end` matched with continuity `order` to `target`'s
/// `target_end`, as one smooth path through the junction: the matched curve
/// leaves the junction the way `target` leaves it ([`Jet::leaving`]), at any
/// angle between the two curves, so the result reads angle 0 in
/// [`curve_end_continuity`] (from `target_end` into `end`).
pub fn match_curve_to(
    curve: &BsplineCurve,
    end: CurveEnd,
    target: &BsplineCurve,
    target_end: CurveEnd,
    order: usize,
    keep_other: bool,
) -> Result<BsplineCurve, ShapeError> {
    let jet = Jet::leaving(target, target_end)?;
    match_curve_end_oriented(curve, end, &jet, order, keep_other)
}

/// As [`match_curve_end`], with the orientation given, not guessed:
/// `target.d1` points from the junction into the matched curve (for a
/// target curve, out of it: [`Jet::leaving`]). The curve's derivatives at
/// `end`, read away from the junction, become `λᵏ·Dₖ` with `λ > 0`.
pub fn match_curve_end_oriented(
    curve: &BsplineCurve,
    end: CurveEnd,
    target: &Jet,
    order: usize,
    keep_other: bool,
) -> Result<BsplineCurve, ShapeError> {
    if order > MAX_CURVE_ORDER {
        return Err(ShapeError::BadOrder {
            order,
            max: MAX_CURVE_ORDER,
        });
    }
    if curve.is_rational() {
        return Err(ShapeError::Rational);
    }
    if !target.finite() {
        return Err(ShapeError::NotFinite);
    }
    let mut c = curve.to_clamped();
    if end == CurveEnd::End {
        c = c.reversed();
    }
    if c.degree() < order {
        c = c.elevate(order - c.degree())?;
    }
    let need = (order + 1) * if keep_other { 2 } else { 1 };
    let mut guard = 0;
    while c.points().len() < need {
        guard += 1;
        if guard > 8 {
            return Err(ShapeError::Degenerate);
        }
        c = c.refine_knots(&span_mids(&c.breaks()))?;
    }
    let p = c.degree();
    let n = c.points().len();
    let [a, b] = c.domain();
    let mut ders = vec![target.point];
    if order >= 1 {
        let t1 = target.d1.length();
        if !(t1 > 0.0) {
            return Err(ShapeError::DegenerateTarget);
        }
        let own = c.d1(a);
        let len = polygon_length(c.points());
        let mut speed = own.length();
        if !(speed > 1e-12 * len) {
            speed = len / (b - a);
        }
        if !(speed > 0.0) {
            return Err(ShapeError::Degenerate);
        }
        let lam = speed / t1;
        let mut f = 1.0;
        for k in 1..=order {
            f *= lam;
            ders.push(target.derivative(k) * f);
        }
    }
    let mut pts = c.points().to_vec();
    for (i, q) in end_points(c.knots(), p, n, false, &ders) {
        pts[i] = q;
    }
    if pts.iter().any(|q| !q.is_finite()) {
        return Err(ShapeError::NotFinite);
    }
    let out = BsplineCurve::new(p, c.knots().to_vec(), pts, None)?;
    Ok(if end == CurveEnd::End {
        out.reversed()
    } else {
        out
    })
}

// ---------------------------------------------------------------------------
// 5. Curvature comb
// ---------------------------------------------------------------------------

/// The first derivative's length below which a comb sample is a cusp (the
/// direction and the curvature are undefined there) and is left out.
const CUSP_SPEED: f64 = 1e-12;

/// Curvature comb samples of any curve given by its derivatives
/// (`ders(t) = [C, C', C'']`) at `count` (at least 2) evenly spaced
/// parameters of `range`. Cusps (a vanishing first derivative) and points
/// whose derivatives are not finite are left out; the `t` of each sample
/// says where it is.
pub fn comb_samples(
    ders: impl Fn(f64) -> [DVec3; 3],
    range: [f64; 2],
    count: usize,
) -> Result<Vec<CombSample>, ShapeError> {
    let [a, b] = range;
    if !(a.is_finite() && b.is_finite()) {
        return Err(ShapeError::NotFinite);
    }
    Ok(uniform(a, b, count)
        .into_iter()
        .filter_map(|t| comb_sample(t, ders(t)))
        .collect())
}

/// The comb sample at `t`, where the curve has the point and derivatives
/// given; `None` at a cusp and where they are not finite.
pub fn comb_sample(t: f64, [p, d1, d2]: [DVec3; 3]) -> Option<CombSample> {
    if !(p.is_finite() && d1.is_finite() && d2.is_finite()) || d1.length() < CUSP_SPEED {
        return None;
    }
    let k = curvature_vector(d1, d2);
    let curvature = k.length();
    let ok = curvature.is_finite() && curvature > 0.0;
    Some(CombSample {
        t,
        point: p,
        normal: if ok { k / curvature } else { DVec3::ZERO },
        curvature: if ok { curvature } else { 0.0 },
    })
}

/// Curvature comb samples of a B-spline curve: `per_span` (at least 1)
/// evenly spaced samples in every knot span and the end; cusps are left out
/// as in [`comb_samples`].
pub fn curvature_comb(
    curve: &BsplineCurve,
    per_span: usize,
) -> Result<Vec<CombSample>, ShapeError> {
    let ts = span_samples(&curve.breaks(), per_span);
    let mut out = Vec::with_capacity(ts.len());
    for t in ts {
        let d = curve.ders(t);
        if !d[0].is_finite() {
            return Err(ShapeError::NotFinite);
        }
        out.extend(comb_sample(t, d));
    }
    Ok(out)
}

/// One line of a drawn curvature comb: a tooth (from the curve point to its
/// tip) or a piece of the envelope through the tips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombLine {
    pub from: DVec3,
    pub to: DVec3,
    pub envelope: bool,
}

impl CombSample {
    /// The end of its tooth, in a comb of the scale `scale` ([`comb_scale`]).
    pub fn tip(&self, scale: f64) -> DVec3 {
        self.point - self.normal * (self.curvature * scale)
    }
}

/// The length of a tooth for each unit of curvature, in the comb of one
/// curve's `samples` ([`comb_lines`]).
pub fn comb_scale(samples: &[CombSample], scale_percent: f64) -> f64 {
    let Some(first) = samples.first() else {
        return 0.0;
    };
    let (mut lo, mut hi) = (first.point, first.point);
    for s in samples {
        lo = lo.min(s.point);
        hi = hi.max(s.point);
    }
    let half = (hi - lo).length() / 2.0;
    scale_percent / 100.0 * half * half / 8.0
}

/// The teeth and the envelope of the comb of one curve's `samples`. A tooth
/// points to the outside of the bend (against the principal normal) and is
/// `curvature · scale` long, with `scale` = `scale_percent` / 100 times an
/// eighth of the square of half the samples' extent: the teeth of a circle
/// are a quarter of its radius at 100. No tooth where the curve is straight,
/// no envelope piece between two straight samples, and no line whose end is
/// not finite (a near-cusp curvature overflowing).
pub fn comb_lines(samples: &[CombSample], scale_percent: f64) -> Vec<CombLine> {
    let scale = comb_scale(samples, scale_percent);
    let tips: Vec<DVec3> = samples.iter().map(|s| s.tip(scale)).collect();
    let mut lines = Vec::with_capacity(samples.len() * 2);
    for (s, &tip) in samples.iter().zip(&tips) {
        if s.curvature > 0.0 && tip.is_finite() {
            lines.push(CombLine {
                from: s.point,
                to: tip,
                envelope: false,
            });
        }
    }
    for (t, s) in tips.windows(2).zip(samples.windows(2)) {
        if s.iter().any(|s| s.curvature > 0.0) && t[0].is_finite() && t[1].is_finite() {
            lines.push(CombLine {
                from: t[0],
                to: t[1],
                envelope: true,
            });
        }
    }
    lines
}
