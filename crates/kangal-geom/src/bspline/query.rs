// SPDX-License-Identifier: AGPL-3.0-or-later
//! Queries: bounding box, tessellation, closest point, arc length,
//! curvature, monotone spans.

use super::{Bspline, Vector, H};

/// De Casteljau subdivision of a homogeneous Bezier piece at fraction `f`.
pub(crate) fn split_bezier<P: Vector>(pts: &[H<P>], f: f64) -> (Vec<H<P>>, Vec<H<P>>) {
    let n = pts.len();
    let mut work = pts.to_vec();
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    left.push(work[0]);
    right.push(work[n - 1]);
    for level in 1..n {
        for i in 0..n - level {
            work[i] = work[i].lerp(work[i + 1], f);
        }
        left.push(work[0]);
        right.push(work[n - 1 - level]);
    }
    right.reverse();
    (left, right)
}

/// Distance from `q` to the segment `[a, b]`.
pub(crate) fn dist_to_segment<P: Vector>(q: P, a: P, b: P) -> f64 {
    let ab = b - a;
    let l2 = ab.dot(ab);
    let s = if l2 > 0.0 {
        ((q - a).dot(ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (q - (a + ab * s)).norm()
}

/// The box of the projected control points.
pub(crate) fn hull<P: Vector>(pts: &[H<P>]) -> (P, P) {
    let first = pts[0].point();
    pts[1..].iter().fold((first, first), |(lo, hi), h| {
        let q = h.point();
        (lo.min_by(q), hi.max_by(q))
    })
}

/// How far the control points of a piece stray from its chord.
pub(crate) fn flatness<P: Vector>(pts: &[H<P>]) -> f64 {
    let (a, b) = (pts[0].point(), pts[pts.len() - 1].point());
    pts[1..pts.len() - 1]
        .iter()
        .map(|h| dist_to_segment(h.point(), a, b))
        .fold(0.0, f64::max)
}

fn tight_box<P: Vector>(pts: &[H<P>], depth: usize, acc: &mut Option<(P, P)>) {
    let (lo, hi) = hull(pts);
    let (a, b) = (pts[0].point(), pts[pts.len() - 1].point());
    let (elo, ehi) = (a.min_by(b), a.max_by(b));
    let excess = (lo - elo).norm() + (hi - ehi).norm();
    if depth >= 8 || excess <= 1e-12 * (1.0 + (hi - lo).norm()) {
        *acc = Some(match *acc {
            None => (lo, hi),
            Some((l, h)) => (l.min_by(lo), h.max_by(hi)),
        });
        return;
    }
    let (l, r) = split_bezier(pts, 0.5);
    tight_box(&l, depth + 1, acc);
    tight_box(&r, depth + 1, acc);
}

fn flat_params<P: Vector>(
    pts: &[H<P>],
    t0: f64,
    t1: f64,
    tol: f64,
    depth: usize,
    out: &mut Vec<f64>,
) {
    if depth >= 30 || flatness(pts) <= tol {
        out.push(t1);
        return;
    }
    let tm = 0.5 * (t0 + t1);
    let (l, r) = split_bezier(pts, 0.5);
    flat_params(&l, t0, tm, tol, depth + 1, out);
    flat_params(&r, tm, t1, tol, depth + 1, out);
}

/// 7-point Gauss–Legendre nodes on `[-1, 1]` and weights.
const GL_X: [f64; 7] = [
    -0.949_107_912_342_758_5,
    -0.741_531_185_599_394_4,
    -0.405_845_151_377_397_2,
    0.0,
    0.405_845_151_377_397_2,
    0.741_531_185_599_394_4,
    0.949_107_912_342_758_5,
];
const GL_W: [f64; 7] = [
    0.129_484_966_168_869_7,
    0.279_705_391_489_276_7,
    0.381_830_050_505_118_9,
    0.417_959_183_673_469_4,
    0.381_830_050_505_118_9,
    0.279_705_391_489_276_7,
    0.129_484_966_168_869_7,
];

pub(crate) fn gauss(f: &dyn Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    let (m, h) = (0.5 * (a + b), 0.5 * (b - a));
    GL_X.iter()
        .zip(GL_W)
        .map(|(&x, w)| w * f(m + h * x))
        .sum::<f64>()
        * h
}

/// Adaptive Gauss–Legendre: halves until the two halves agree with the
/// whole within the share of the tolerance, or within the rounding of the
/// sums: a tolerance below that is never met, and each further halving would
/// double the work for nothing.
pub fn integrate(f: &dyn Fn(f64) -> f64, a: f64, b: f64, tol: f64) -> f64 {
    /// `least` is the rounding of the whole result.
    struct Halves<'a> {
        f: &'a dyn Fn(f64) -> f64,
        least: f64,
    }
    impl Halves<'_> {
        fn sum(&self, a: f64, b: f64, whole: f64, tol: f64, depth: usize) -> f64 {
            let m = 0.5 * (a + b);
            let (l, r) = (gauss(self.f, a, m), gauss(self.f, m, b));
            let rounding = (32.0 * f64::EPSILON * (l.abs() + r.abs())).max(self.least);
            if depth >= 40 || (l + r - whole).abs() <= tol.max(rounding) {
                return l + r;
            }
            self.sum(a, m, l, 0.5 * tol, depth + 1) + self.sum(m, b, r, 0.5 * tol, depth + 1)
        }
    }
    if b <= a {
        return 0.0;
    }
    let whole = gauss(f, a, b);
    let least = f64::EPSILON * whole.abs();
    Halves { f, least }.sum(a, b, whole, tol, 0)
}

impl<P: Vector> Bspline<P> {
    /// The box of the control points (contains the curve: positive weights
    /// keep it in the hull of its control points).
    pub fn hull_box(&self) -> (P, P) {
        let first = self.points[0];
        self.points
            .iter()
            .fold((first, first), |(lo, hi), &q| (lo.min_by(q), hi.max_by(q)))
    }

    /// A box that contains the curve, tightened from the control polygon:
    /// the union of the hull boxes of its Bezier pieces, each subdivided
    /// where its control points reach past its ends.
    pub fn bbox(&self) -> (P, P) {
        let mut acc = None;
        for (_, _, pts) in self.bezier_hom() {
            tight_box(&pts, 0, &mut acc);
        }
        acc.unwrap_or_else(|| self.hull_box())
    }

    /// Distinct parameters of the knots strictly inside `(t0, t1)` (shifted
    /// by whole periods for periodic curves), with `t0` and `t1`.
    pub(crate) fn breaks_in(&self, t0: f64, t1: f64) -> Vec<f64> {
        let mut out = vec![t0];
        let br = self.breaks();
        match self.period() {
            None => out.extend(br.iter().copied().filter(|&k| k > t0 && k < t1)),
            Some(period) => {
                let [a, _] = self.domain();
                let first = ((t0 - a) / period).floor() as i64 - 1;
                let last = ((t1 - a) / period).ceil() as i64 + 1;
                for q in first..=last {
                    for &k in &br[..br.len() - 1] {
                        let v = k + q as f64 * period;
                        if v > t0 && v < t1 {
                            out.push(v);
                        }
                    }
                }
                out.sort_by(f64::total_cmp);
            }
        }
        out.push(t1);
        out
    }

    /// Parameters `t0 = s_0 < … < s_k = t1` such that the polyline through
    /// `C(s_i)` stays within `tol` of the curve, every knot in between
    /// included (shared by neighbouring pieces: no cracks). Adaptive: each
    /// Bezier piece is halved until its control points lie within `tol` of
    /// its chord (the curve lies in their hull). Periodic curves accept a
    /// range over the seam, `t0 < t1 ≤ t0 + T`.
    pub fn tessellate_range(&self, t0: f64, t1: f64, tol: f64) -> Vec<f64> {
        let tol = if tol.is_finite() && tol > 0.0 {
            tol
        } else {
            crate::tol::LINEAR
        };
        let Ok(piece) = self.segment(t0, t1) else {
            return vec![t0, t1];
        };
        let mut out = vec![piece.domain()[0]];
        for (s0, s1, pts) in piece.bezier_hom() {
            flat_params(&pts, s0, s1, tol, 0, &mut out);
        }
        // `segment` keeps the parameter; snap the ends to the request.
        out[0] = t0;
        let n = out.len();
        out[n - 1] = t1;
        out
    }

    /// [`Bspline::tessellate_range`] over the whole domain.
    pub fn tessellate(&self, tol: f64) -> Vec<f64> {
        let [a, b] = self.domain();
        self.tessellate_range(a, b, tol)
    }

    /// The points of [`Bspline::tessellate`].
    pub fn tessellate_points(&self, tol: f64) -> Vec<P> {
        self.tessellate(tol)
            .into_iter()
            .map(|t| self.eval(t))
            .collect()
    }

    /// Curvature `|C' ∧ C''| / |C'|³` (infinite at a cusp).
    pub fn curvature(&self, t: f64) -> f64 {
        let [_, d1, d2] = self.ders(t);
        let l2 = d1.dot(d1);
        if l2 == 0.0 {
            return if d2.dot(d2) == 0.0 {
                0.0
            } else {
                f64::INFINITY
            };
        }
        let wedge = (l2 * d2.dot(d2) - d1.dot(d2).powi(2)).max(0.0).sqrt();
        wedge / (l2 * l2.sqrt())
    }

    /// Safeguarded Newton for a zero of `C'·(C − q)` in `[lo, hi]`.
    pub(crate) fn refine_min(&self, q: P, t: f64, mut lo: f64, mut hi: f64) -> f64 {
        let mut t = t;
        let scale = 1.0 + lo.abs().max(hi.abs());
        for _ in 0..100 {
            let [c, d1, d2] = self.ders(t);
            let r = c - q;
            let f = d1.dot(r);
            let fp = d2.dot(r) + d1.dot(d1);
            if f > 0.0 {
                hi = t;
            } else if f < 0.0 {
                lo = t;
            } else {
                return t;
            }
            let mut next = if fp > 0.0 { t - f / fp } else { f64::NAN };
            if !(next > lo && next < hi) {
                next = 0.5 * (lo + hi);
            }
            if (next - t).abs() <= 1e-15 * scale || hi - lo <= 1e-15 * scale {
                return next;
            }
            t = next;
        }
        t
    }

    /// Arc length over `[t0, t1]` (periodic: any `t0 ≤ t1`), adaptive
    /// Gauss–Legendre per knot span to the absolute tolerance `tol`.
    pub fn length_between(&self, t0: f64, t1: f64, tol: f64) -> f64 {
        if !(t0.is_finite() && t1 > t0) {
            return 0.0;
        }
        let (t0, t1) = if self.periodic {
            (t0, t1)
        } else {
            let [a, b] = self.domain();
            (t0.max(a), t1.min(b))
        };
        let br = self.breaks_in(t0, t1);
        let share = tol / (br.len() - 1).max(1) as f64;
        br.windows(2)
            .map(|w| {
                let mid = self.normalize(0.5 * (w[0] + w[1]));
                let span = self.span(mid);
                let shift = mid - 0.5 * (w[0] + w[1]);
                let speed = |t: f64| self.ders_in(span, t + shift)[1].norm();
                integrate(&speed, w[0], w[1], share)
            })
            .sum()
    }

    /// Length of the whole curve (relative accuracy about 1e-12).
    pub fn length(&self) -> f64 {
        let [a, b] = self.domain();
        let poly: f64 = self.points.windows(2).map(|w| (w[1] - w[0]).norm()).sum();
        self.length_between(a, b, 1e-13 * poly.max(1e-300))
    }

    /// The parameter at arc length `s` from the start of the domain
    /// (clamped to the ends), to the length tolerance `tol`.
    pub fn param_at_length(&self, s: f64, tol: f64) -> f64 {
        let [a, b] = self.domain();
        let total = self.length_between(a, b, tol * 0.1);
        if s <= 0.0 {
            return a;
        }
        if s >= total {
            return b;
        }
        let (mut lo, mut hi) = (a, b);
        let mut t = a + (b - a) * s / total;
        for _ in 0..100 {
            let g = self.length_between(a, t, tol * 0.1) - s;
            if g.abs() <= tol {
                return t;
            }
            if g > 0.0 {
                hi = t;
            } else {
                lo = t;
            }
            let speed = self.d1(t).norm();
            let mut next = if speed > 0.0 { t - g / speed } else { f64::NAN };
            if !(next > lo && next < hi) {
                next = 0.5 * (lo + hi);
            }
            if hi - lo <= 1e-15 * (1.0 + a.abs().max(b.abs())) {
                return next;
            }
            t = next;
        }
        t
    }

    /// The point at arc length `s` from the start.
    pub fn point_at_length(&self, s: f64, tol: f64) -> P {
        self.eval(self.param_at_length(s, tol))
    }

    /// Parameter intervals covering the domain in order, on each of which
    /// `C(t)·dir` is monotone: split where `C'(t)·dir` changes sign (inside a
    /// span: by bisection between dense samples; at a corner knot: at the
    /// knot).
    pub fn monotone_spans(&self, dir: P) -> Vec<[f64; 2]> {
        let [a, b] = self.domain();
        let br = self.breaks();
        let k = 4 * (self.degree + 1);
        let scale =
            self.points.iter().fold(0.0f64, |m, p| m.max(p.norm())) * dir.norm() / (b - a) + 1e-300;
        let eps = 1e-12 * scale;
        // (parameter, span, value) samples, one-sided at the span ends.
        let mut cuts = vec![a];
        let mut last: Option<(f64, usize, f64)> = None;
        for w in br.windows(2) {
            let span = self.span(0.5 * (w[0] + w[1]));
            let g = |t: f64| self.ders_in(span, t)[1].dot(dir);
            for j in 0..=k {
                let t = w[0] + (w[1] - w[0]) * j as f64 / k as f64;
                let v = g(t);
                if v.abs() <= eps {
                    continue;
                }
                if let Some((t_prev, s_prev, v_prev)) = last {
                    if (v > 0.0) != (v_prev > 0.0) {
                        let cut = if s_prev == span {
                            // Bisection on this span's derivative.
                            let (mut lo, mut hi) = (t_prev, t);
                            for _ in 0..200 {
                                let mid = 0.5 * (lo + hi);
                                if mid <= lo || mid >= hi {
                                    break;
                                }
                                if (g(mid) > 0.0) == (v_prev > 0.0) {
                                    lo = mid;
                                } else {
                                    hi = mid;
                                }
                            }
                            0.5 * (lo + hi)
                        } else {
                            // A corner: the sign changes at the knot.
                            w[0]
                        };
                        if cut > *cuts.last().unwrap_or(&a) && cut < b {
                            cuts.push(cut);
                        }
                    }
                }
                last = Some((t, span, v));
            }
        }
        cuts.push(b);
        cuts.windows(2).map(|w| [w[0], w[1]]).collect()
    }
}
