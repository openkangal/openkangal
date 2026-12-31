// SPDX-License-Identifier: AGPL-3.0-or-later
//! Spline spaces of one direction and the least-squares projector onto
//! them (docs/design/surface-fitting.md §1).
//!
//! A [`KnotSpace`] is a degree, the distinct knot values (breaks) with their
//! multiplicities, and whether the direction is clamped or periodic. The
//! [`Projector`] of a space and a list of sample parameters maps sampled
//! values (homogeneous 4D coordinates `(w·x, w·y, w·z, w)`) to the
//! coefficients of the least-squares spline through them. A clamped
//! projector interpolates the first and the last sample when they sit on
//! the domain ends, so the end coefficients depend on the end values only
//! (boundary curves of a tensor-product fit then depend only on the
//! boundary data). The projector is linear and reproduces every element of
//! the space exactly (up to rounding): fitting a function of the space
//! gives back its coefficients.
//!
//! The normal equations are banded for a clamped space (bandwidth = the
//! degree); a periodic space wraps the band into the corners. Both are solved
//! by a Cholesky factorisation of the matrix's envelope (each row from its
//! first non-zero on), which takes no fill outside it: a periodic space costs
//! its last `degree` rows in full, not the whole matrix (a closed fillet's
//! offset has some 2000 coefficients along it).

use super::refine::find_span;
use super::{basis_ders, Bspline, BsplineError, MAX_DEGREE};
use glam::DVec2;

/// One direction's spline space; see the module documentation.
#[derive(Clone, Debug, PartialEq)]
pub struct KnotSpace {
    degree: usize,
    breaks: Vec<f64>,
    mults: Vec<usize>,
    periodic: bool,
}

impl KnotSpace {
    /// A space of `degree` over the increasing `breaks` (domain ends
    /// included). `mults[k]` is the multiplicity of break `k` (one entry
    /// per break, at most `degree`); the ends of a clamped space always get
    /// `degree + 1` and their entries are ignored, as is the last entry of a
    /// periodic space (it is the first break plus the period).
    pub fn new(
        degree: usize,
        breaks: Vec<f64>,
        mults: Vec<usize>,
        periodic: bool,
    ) -> Result<KnotSpace, BsplineError> {
        if degree == 0 || degree > MAX_DEGREE {
            return Err(BsplineError::BadDegree { degree });
        }
        if breaks.len() < 2 || mults.len() != breaks.len() {
            return Err(BsplineError::BadParameter);
        }
        if breaks.iter().any(|b| !b.is_finite()) || breaks.windows(2).any(|w| w[1] <= w[0]) {
            return Err(BsplineError::BadParameter);
        }
        let n = breaks.len();
        let inner = if periodic { 0..n - 1 } else { 1..n - 1 };
        if mults[inner].iter().any(|&m| m == 0 || m > degree) {
            return Err(BsplineError::BadParameter);
        }
        let s = KnotSpace {
            degree,
            breaks,
            mults,
            periodic,
        };
        // A periodic space needs at least two distinct coefficients.
        if periodic && s.count() < 2 {
            return Err(BsplineError::TooFewPoints {
                points: s.count(),
                needed: 2,
            });
        }
        Ok(s)
    }

    /// `spans` equal spans over `[a, b]`, simple inner knots.
    pub fn uniform(
        degree: usize,
        a: f64,
        b: f64,
        spans: usize,
        periodic: bool,
    ) -> Result<KnotSpace, BsplineError> {
        let spans = spans.max(1);
        let breaks = (0..=spans)
            .map(|k| {
                if k == spans {
                    b
                } else {
                    a + (b - a) * k as f64 / spans as f64
                }
            })
            .collect();
        KnotSpace::new(degree, breaks, vec![1; spans + 1], periodic)
    }

    /// The space of a curve's knot vector.
    pub fn of_knots(degree: usize, knots: &[f64], count: usize, periodic: bool) -> KnotSpace {
        let (a, b) = (knots[degree], knots[count]);
        let mut breaks = vec![a];
        let mut mults = vec![if periodic { 0 } else { degree + 1 }];
        for &k in &knots[degree + 1..count] {
            if k <= a || k >= b {
                continue;
            }
            if k == *breaks.last().unwrap_or(&a) {
                *mults.last_mut().unwrap_or(&mut 0) += 1;
            } else {
                breaks.push(k);
                mults.push(1);
            }
        }
        if periodic {
            // The seam knot: how many of the full-form knots sit at `a`.
            mults[0] = knots.iter().filter(|&&k| k == a).count().clamp(1, degree);
        }
        breaks.push(b);
        mults.push(degree + 1);
        KnotSpace {
            degree,
            breaks,
            mults,
            periodic,
        }
    }

    pub fn degree(&self) -> usize {
        self.degree
    }

    pub fn breaks(&self) -> &[f64] {
        &self.breaks
    }

    pub fn is_periodic(&self) -> bool {
        self.periodic
    }

    pub fn domain(&self) -> [f64; 2] {
        [self.breaks[0], self.breaks[self.breaks.len() - 1]]
    }

    /// The multiplicity of break `k`.
    pub fn mult(&self, k: usize) -> usize {
        self.mults[k]
    }

    /// The number of distinct coefficients (periodic: one period).
    pub fn count(&self) -> usize {
        let n = self.breaks.len();
        if self.periodic {
            self.mults[..n - 1].iter().sum()
        } else {
            self.mults[1..n - 1].iter().sum::<usize>() + self.degree + 1
        }
    }

    /// The number of coefficients of the full form (periodic: the last
    /// `degree` repeat the first).
    pub fn full_count(&self) -> usize {
        if self.periodic {
            self.count() + self.degree
        } else {
            self.count()
        }
    }

    /// The knot vector: clamped, or the full form of a periodic space.
    pub fn knots(&self) -> Vec<f64> {
        let p = self.degree;
        let n = self.breaks.len();
        if !self.periodic {
            let mut k = vec![self.breaks[0]; p + 1];
            for i in 1..n - 1 {
                k.extend(std::iter::repeat_n(self.breaks[i], self.mults[i]));
            }
            k.extend(std::iter::repeat_n(self.breaks[n - 1], p + 1));
            return k;
        }
        self.probe().knots().to_vec()
    }

    /// The knot values of one period (`count + 1` entries) of a periodic
    /// space.
    fn period_knots(&self) -> Vec<f64> {
        let n = self.breaks.len();
        let mut k = Vec::with_capacity(self.count() + 1);
        for i in 0..n - 1 {
            k.extend(std::iter::repeat_n(self.breaks[i], self.mults[i]));
        }
        k.push(self.breaks[n - 1]);
        k
    }

    /// A curve of the space with zero coefficients: its spans and basis.
    fn probe(&self) -> Bspline<DVec2> {
        let made = if self.periodic {
            Bspline::periodic(
                self.degree,
                &self.period_knots(),
                vec![DVec2::ZERO; self.count()],
                None,
            )
        } else {
            let knots = self.knots();
            let n = knots.len() - self.degree - 1;
            Bspline::new(self.degree, knots, vec![DVec2::ZERO; n], None)
        };
        made.expect("a valid knot space")
    }

    /// The space with the break `t` (inside the domain, not a break yet)
    /// added with multiplicity `mult`.
    pub fn with_break(&self, t: f64, mult: usize) -> KnotSpace {
        let k = self.breaks.partition_point(|&b| b < t);
        let mut s = self.clone();
        if k == 0 || k >= s.breaks.len() || s.breaks[k] == t {
            return s;
        }
        s.breaks.insert(k, t);
        s.mults.insert(k, mult.clamp(1, s.degree));
        s
    }

    /// The span index (into the breaks) holding `t`.
    pub fn span_of(&self, t: f64) -> usize {
        let n = self.breaks.len();
        self.breaks
            .partition_point(|&b| b <= t)
            .saturating_sub(1)
            .min(n - 2)
    }

    /// Sample parameters: every span cut into `per` equal parts (ends
    /// included; a periodic space leaves out the end of the period).
    pub fn samples(&self, per: usize) -> Vec<f64> {
        let per = per.max(1);
        let mut out = vec![self.breaks[0]];
        for w in self.breaks.windows(2) {
            for j in 1..=per {
                out.push(if j == per {
                    w[1]
                } else {
                    w[0] + (w[1] - w[0]) * j as f64 / per as f64
                });
            }
        }
        if self.periodic {
            out.pop();
        }
        out
    }

    /// The Greville abscissae (knot averages), one per coefficient, sorted
    /// (periodic: one period, wrapped into the domain). Interpolation at
    /// them is well posed for every space.
    pub fn greville(&self) -> Vec<f64> {
        let p = self.degree;
        let [a, b] = self.domain();
        if p == 0 {
            return self
                .breaks
                .windows(2)
                .map(|w| 0.5 * (w[0] + w[1]))
                .collect();
        }
        let knots = self.knots();
        let mut out: Vec<f64> = (0..self.count())
            .map(|i| knots[i + 1..=i + p].iter().sum::<f64>() / p as f64)
            .map(|t| {
                if self.periodic {
                    let r = a + (t - a).rem_euclid(b - a);
                    if r >= b {
                        a
                    } else {
                        r
                    }
                } else {
                    t.clamp(a, b)
                }
            })
            .collect();
        out.sort_by(f64::total_cmp);
        out
    }

    /// The space with its degree raised to `degree` (inner multiplicities
    /// grow by the difference, so it contains the old space) and every inner
    /// break's multiplicity raised by `extra` more (capped at the degree).
    pub fn elevated(&self, degree: usize, extra: usize) -> KnotSpace {
        let degree = degree.max(self.degree).min(MAX_DEGREE);
        let up = degree - self.degree;
        let n = self.breaks.len();
        let mults = (0..n)
            .map(|k| {
                let inner = if self.periodic {
                    k < n - 1
                } else {
                    k > 0 && k < n - 1
                };
                if inner {
                    (self.mults[k] + up + extra).min(degree)
                } else {
                    degree + 1
                }
            })
            .collect();
        KnotSpace {
            degree,
            breaks: self.breaks.clone(),
            mults,
            periodic: self.periodic,
        }
    }

    /// The clamped space with its domain grown by `lo` before and `hi` after
    /// (the end spans' polynomials continue there).
    pub fn extended(&self, lo: f64, hi: f64) -> KnotSpace {
        let mut s = self.clone();
        if self.periodic {
            return s;
        }
        let n = s.breaks.len();
        s.breaks[0] -= lo.max(0.0);
        s.breaks[n - 1] += hi.max(0.0);
        s
    }

    /// For every sample, the full-form indices and values of the basis
    /// functions that do not vanish there.
    fn basis_rows(&self, samples: &[f64]) -> Vec<(usize, Vec<f64>)> {
        let probe = self.probe();
        let p = self.degree;
        samples
            .iter()
            .map(|&t| {
                let t = probe.normalize(t);
                let span = probe.span(t);
                let b = probe.basis(span, t)[0];
                (span - p, b[..=p].to_vec())
            })
            .collect()
    }
}

/// A factorised symmetric positive definite matrix, stored by its envelope:
/// row `i` from its first non-zero column `first[i]` to the diagonal (a
/// Cholesky factor has no fill outside the envelope of its matrix).
#[derive(Clone, Debug)]
pub(super) struct Cholesky {
    n: usize,
    first: Vec<usize>,
    /// Row `i` holds `L[i][first[i] ..= i]`.
    l: Vec<Vec<f64>>,
    /// Per column `j`, the rows `k > j` whose envelope holds it
    /// (increasing), for the backward substitution.
    below: Vec<Vec<usize>>,
}

impl Cholesky {
    /// Factorises `a` given by the rows of its lower envelope: `a[i][k]` is
    /// entry `(i, first[i] + k)`.
    pub(super) fn new(first: Vec<usize>, mut a: Vec<Vec<f64>>) -> Result<Cholesky, BsplineError> {
        let n = first.len();
        let scale = a
            .iter()
            .flat_map(|r| r.iter())
            .fold(0.0f64, |m, v| m.max(v.abs()));
        if scale == 0.0 || !scale.is_finite() {
            return Err(BsplineError::Singular);
        }
        for i in 0..n {
            let lo = first[i];
            for j in lo..=i {
                // a[i][j] − Σ_k L[i][k] L[j][k]
                let mut sum = a[i][j - lo];
                let klo = lo.max(first[j]);
                for k in klo..j {
                    sum -= a[i][k - lo] * a[j][k - first[j]];
                }
                if j == i {
                    if sum <= 1e-14 * scale {
                        return Err(BsplineError::Singular);
                    }
                    a[i][i - lo] = sum.sqrt();
                } else {
                    a[i][j - lo] = sum / a[j][j - first[j]];
                }
            }
        }
        let mut below = vec![Vec::new(); n];
        for (k, &f) in first.iter().enumerate() {
            for col in &mut below[f..k] {
                col.push(k);
            }
        }
        Ok(Cholesky {
            n,
            first,
            l: a,
            below,
        })
    }

    fn at(&self, i: usize, j: usize) -> f64 {
        self.l[i][j - self.first[i]]
    }

    pub(super) fn solve(&self, b: &mut [[f64; 4]]) {
        let n = self.n;
        for i in 0..n {
            let mut v = b[i];
            for (k, bk) in b.iter().enumerate().take(i).skip(self.first[i]) {
                let l = self.at(i, k);
                for c in 0..4 {
                    v[c] -= l * bk[c];
                }
            }
            let d = self.at(i, i);
            for x in &mut v {
                *x /= d;
            }
            b[i] = v;
        }
        for i in (0..n).rev() {
            let mut v = b[i];
            for &k in &self.below[i] {
                let l = self.at(k, i);
                for c in 0..4 {
                    v[c] -= l * b[k][c];
                }
            }
            let d = self.at(i, i);
            for x in &mut v {
                *x /= d;
            }
            b[i] = v;
        }
    }
}

/// The least-squares projector of a space and its sample parameters; see
/// the module documentation.
#[derive(Clone, Debug)]
pub struct Projector {
    space: KnotSpace,
    /// Distinct coefficients.
    count: usize,
    rows: Vec<(usize, Vec<f64>)>,
    /// The end coefficients are the first and last sample values.
    pinned: bool,
    /// The factorised normal matrix over the free coefficients.
    chol: Option<Cholesky>,
}

impl Projector {
    /// The projector of `space` for values at `samples` (increasing, inside
    /// the domain). A clamped space whose samples start and end on the
    /// domain ends pins the end coefficients to those values. `Singular`
    /// when the samples do not determine every coefficient.
    pub fn new(space: &KnotSpace, samples: &[f64]) -> Result<Projector, BsplineError> {
        if samples.iter().any(|t| !t.is_finite()) || samples.windows(2).any(|w| w[1] <= w[0]) {
            return Err(BsplineError::BadParameter);
        }
        let count = space.count();
        let rows = space.basis_rows(samples);
        let [a, b] = space.domain();
        let pinned = !space.periodic
            && samples.len() >= 2
            && samples[0] == a
            && samples[samples.len() - 1] == b;
        let free = |i: usize| -> Option<usize> {
            if pinned {
                (i > 0 && i + 1 < count).then(|| i - 1)
            } else {
                Some(i)
            }
        };
        let nf = if pinned { count - 2 } else { count };
        let fold = |i: usize| if space.periodic { i % count } else { i };
        let chol = if nf == 0 {
            None
        } else {
            // The envelope: every row from its first non-zero column (the
            // band, `degree` wide, and for a periodic space the last rows
            // reaching back to the first columns).
            let mut first: Vec<usize> = (0..nf).collect();
            for (start, vals) in &rows {
                for r in 0..vals.len() {
                    let Some(i) = free(fold(start + r)) else {
                        continue;
                    };
                    for c in 0..vals.len() {
                        if let Some(j) = free(fold(start + c)) {
                            first[i] = first[i].min(j);
                        }
                    }
                }
            }
            let mut a: Vec<Vec<f64>> = (0..nf).map(|i| vec![0.0; i - first[i] + 1]).collect();
            for (start, vals) in &rows {
                for (r, &vr) in vals.iter().enumerate() {
                    let Some(i) = free(fold(start + r)) else {
                        continue;
                    };
                    for (c, &vc) in vals.iter().enumerate() {
                        let Some(j) = free(fold(start + c)) else {
                            continue;
                        };
                        // The lower part only: (j, i) is met as well.
                        if j <= i {
                            a[i][j - first[i]] += vr * vc;
                        }
                    }
                }
            }
            Some(Cholesky::new(first, a)?)
        };
        Ok(Projector {
            space: space.clone(),
            count,
            rows,
            pinned,
            chol,
        })
    }

    /// The distinct coefficients of the least-squares fit of `values` (one
    /// per sample).
    pub fn apply(&self, values: &[[f64; 4]]) -> Vec<[f64; 4]> {
        let count = self.count;
        let periodic = self.space.periodic;
        let fold = |i: usize| if periodic { i % count } else { i };
        let mut out = vec![[0.0; 4]; count];
        if self.pinned {
            out[0] = values[0];
            out[count - 1] = values[values.len() - 1];
        }
        let Some(chol) = &self.chol else {
            return out;
        };
        let nf = chol.n;
        let off = usize::from(self.pinned);
        let mut rhs = vec![[0.0; 4]; nf];
        for ((start, vals), v) in self.rows.iter().zip(values) {
            // The value less the pinned coefficients' part.
            let mut r = *v;
            if self.pinned {
                for (k, &b) in vals.iter().enumerate() {
                    let i = fold(start + k);
                    if i == 0 || i == count - 1 {
                        for c in 0..4 {
                            r[c] -= b * out[i][c];
                        }
                    }
                }
            }
            for (k, &b) in vals.iter().enumerate() {
                let i = fold(start + k);
                if self.pinned && (i == 0 || i == count - 1) {
                    continue;
                }
                for c in 0..4 {
                    rhs[i - off][c] += b * r[c];
                }
            }
        }
        chol.solve(&mut rhs);
        for (i, x) in rhs.into_iter().enumerate() {
            out[i + off] = x;
        }
        out
    }
}

/// The values of the basis of a clamped knot vector at `t` with their first
/// index (for the interpolation systems).
pub(crate) fn basis_at(knots: &[f64], p: usize, n: usize, t: f64, der: usize) -> (usize, Vec<f64>) {
    let span = find_span(knots, p, n, t);
    let b = basis_ders(knots, p, span, t)[der];
    (span - p, b[..=p].to_vec())
}
