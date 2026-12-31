// SPDX-License-Identifier: AGPL-3.0-or-later
//! Refinement: knot insertion (Boehm), sub-curves and splitting, Bezier
//! extraction, degree elevation, reversal.
//!
//! Every operation works on the homogeneous control points `(wP, w)`, so it
//! is exact for rational curves too. Periodic curves are first opened at the
//! start of their domain into the equivalent clamped curve (same points for
//! every parameter); the results of insertion, splitting, Bezier extraction
//! and elevation are clamped curves.

use super::{basis_values, Bspline, BsplineError, Vector, H, MAX_DEGREE};

/// The knot span of `t` in a knot vector of `n` points of degree `p`: the
/// largest `i` in `[p, n)` with `knots[i] ≤ t`.
pub(crate) fn find_span(knots: &[f64], p: usize, n: usize, t: f64) -> usize {
    (knots[p..n].partition_point(|&u| u <= t) + p)
        .saturating_sub(1)
        .clamp(p, n - 1)
}

/// `t`, or an existing knot that differs from it only by rounding.
fn snap(knots: &[f64], t: f64) -> f64 {
    let scale = 1.0 + t.abs();
    knots
        .iter()
        .copied()
        .find(|&k| (k - t).abs() <= 1e-13 * scale)
        .unwrap_or(t)
}

/// Inserts the knot `t` once (Boehm): with `u_k ≤ t < u_{k+1}`, the new
/// points are `Q_i = (1 − α_i) P_{i−1} + α_i P_i`,
/// `α_i = (t − u_i) / (u_{i+p} − u_i)` for `k − p < i ≤ k`; points before are
/// kept, points after shift by one.
fn insert_once<P: Vector>(knots: &mut Vec<f64>, hp: &mut Vec<H<P>>, p: usize, t: f64) {
    let n = hp.len();
    let k = find_span(knots, p, n, t);
    let mut q = Vec::with_capacity(p);
    for i in k - p + 1..=k {
        let den = knots[i + p] - knots[i];
        let a = if den > 0.0 { (t - knots[i]) / den } else { 0.0 };
        q.push(hp[i - 1].lerp(hp[i], a));
    }
    hp.splice(k - p + 1..k, q);
    knots.insert(k + 1, t);
}

/// Inserts `t` until its multiplicity is at least `target` (at most `p`);
/// returns the knot value used (snapped to an existing knot).
pub(crate) fn insert_to<P: Vector>(
    knots: &mut Vec<f64>,
    hp: &mut Vec<H<P>>,
    p: usize,
    t: f64,
    target: usize,
) -> f64 {
    let t = snap(knots, t);
    let s = knots.iter().filter(|&&k| k == t).count();
    for _ in s..target.min(p) {
        insert_once(knots, hp, p, t);
    }
    t
}

/// The clamped piece `[a, b]` of the curve given by `knots` / `hp` (any knot
/// vector with spans around `a` and `b`).
fn raw_segment<P: Vector>(
    p: usize,
    knots: &[f64],
    hp: &[H<P>],
    a: f64,
    b: f64,
) -> (Vec<f64>, Vec<H<P>>) {
    let (mut k, mut h) = (knots.to_vec(), hp.to_vec());
    let a = insert_to(&mut k, &mut h, p, a, p);
    let b = insert_to(&mut k, &mut h, p, b, p);
    let la = k.iter().rposition(|&u| u == a).unwrap_or(p);
    let ia = la + 1 - p;
    let fb = ia + k[ia..].iter().position(|&u| u == b).unwrap_or(0);
    let ib = fb + p - 1;
    let mut knots = Vec::with_capacity(ib - ia + 3);
    knots.push(a);
    knots.extend_from_slice(&k[ia..=ib]);
    knots.push(b);
    (knots, h[ia - 1..=ib - p].to_vec())
}

impl<P: Vector> Bspline<P> {
    /// The periodic curve unrolled: knots and homogeneous points of an
    /// equivalent (unclamped) knot vector covering `[a − 2T, a + 3T]` or more
    /// around the full-form span `s`.
    fn unrolled(&self, s: usize) -> (Vec<f64>, Vec<H<P>>) {
        let p = self.degree;
        let m = self.points.len() - p;
        let period = self.knots[m + p] - self.knots[p];
        let hp = self.hom();
        let kk = |j: isize| {
            let q = j.div_euclid(m as isize);
            let r = j.rem_euclid(m as isize) as usize;
            self.knots[r] + period * q as f64
        };
        let j0 = s as isize - 2 * p as isize - 2 * m as isize - 1;
        let count = 4 * m + 4 * p + 4;
        let knots = (0..count + p + 1).map(|i| kk(j0 + i as isize)).collect();
        let points = (0..count)
            .map(|i| hp[(j0 + i as isize).rem_euclid(m as isize) as usize])
            .collect();
        (knots, points)
    }

    /// The piece of the curve over `[a, b]` as a clamped curve with that
    /// domain. Clamped curves: `a0 ≤ a < b ≤ b0`. Periodic curves: `a` is
    /// taken modulo the period and `a < b ≤ a + T` (the piece may run over
    /// the seam).
    pub fn segment(&self, a: f64, b: f64) -> Result<Self, BsplineError> {
        let p = self.degree;
        let [a0, b0] = self.domain();
        if !(a.is_finite() && b.is_finite() && b > a) {
            return Err(BsplineError::BadParameter);
        }
        let eps = 1e-12 * (b0 - a0).max(a0.abs()).max(b0.abs()).max(1.0);
        let (knots, hp) = if self.periodic {
            let period = b0 - a0;
            if b - a > period + eps {
                return Err(BsplineError::BadParameter);
            }
            let na = self.normalize(a);
            let nb = na + (b - a).min(period);
            let (k, h) = self.unrolled(self.span(na));
            raw_segment(p, &k, &h, na, nb)
        } else {
            if a < a0 - eps || b > b0 + eps {
                return Err(BsplineError::BadParameter);
            }
            let (a, b) = (a.max(a0), b.min(b0));
            if b - a <= eps {
                return Err(BsplineError::BadParameter);
            }
            raw_segment(p, &self.knots, &self.hom(), a, b)
        };
        Bspline::from_hom(p, knots, &hp, self.is_rational(), false)
    }

    /// The equivalent clamped curve over the same domain (a clone for a
    /// clamped curve).
    pub fn to_clamped(&self) -> Self {
        if !self.periodic {
            return self.clone();
        }
        let [a, b] = self.domain();
        self.segment(a, b).unwrap_or_else(|_| self.clone())
    }

    /// A periodic curve opened at `t`: the clamped curve over
    /// `[t, t + T]` that runs once around (clamped curves: a clone).
    pub fn open_at(&self, t: f64) -> Result<Self, BsplineError> {
        match self.period() {
            None => Ok(self.clone()),
            Some(period) => {
                let t = self.normalize(t);
                self.segment(t, t + period)
            }
        }
    }

    /// The curve with the knot `t` inserted `times` times (Boehm). The
    /// geometry is unchanged. Refused when `t` is not inside the domain or
    /// the knot would repeat more than `degree` times.
    pub fn insert_knot(&self, t: f64, times: usize) -> Result<Self, BsplineError> {
        let c = self.to_clamped();
        let p = c.degree;
        let [a, b] = c.domain();
        if !(t > a && t < b) {
            return Err(BsplineError::BadParameter);
        }
        let mut knots = c.knots.clone();
        let mut hp = c.hom();
        let t = snap(&knots, t);
        let s = knots.iter().filter(|&&k| k == t).count();
        if s + times > p {
            return Err(BsplineError::KnotMultiplicity {
                index: find_span(&knots, p, hp.len(), t),
                multiplicity: s + times,
                max: p,
            });
        }
        insert_to(&mut knots, &mut hp, p, t, s + times);
        Bspline::from_hom(p, knots, &hp, c.is_rational(), false)
    }

    /// Knot refinement: the curve with every value of `new_knots` inserted
    /// once (a value may appear several times to raise its multiplicity).
    /// The geometry is unchanged. Refused like [`Bspline::insert_knot`].
    pub fn refine_knots(&self, new_knots: &[f64]) -> Result<Self, BsplineError> {
        let c = self.to_clamped();
        let p = c.degree;
        let [a, b] = c.domain();
        let mut knots = c.knots.clone();
        let mut hp = c.hom();
        let mut sorted = new_knots.to_vec();
        sorted.sort_by(f64::total_cmp);
        for t in sorted {
            if !(t > a && t < b) {
                return Err(BsplineError::BadParameter);
            }
            let t = snap(&knots, t);
            let s = knots.iter().filter(|&&k| k == t).count();
            if s + 1 > p {
                return Err(BsplineError::KnotMultiplicity {
                    index: find_span(&knots, p, hp.len(), t),
                    multiplicity: s + 1,
                    max: p,
                });
            }
            insert_once(&mut knots, &mut hp, p, t);
        }
        Bspline::from_hom(p, knots, &hp, c.is_rational(), false)
    }

    /// The two pieces `[a, t]` and `[t, b]` (periodic curves: of the curve
    /// opened at the start of the domain).
    pub fn split(&self, t: f64) -> Result<(Self, Self), BsplineError> {
        let c = self.to_clamped();
        let [a, b] = c.domain();
        let eps = 1e-12 * (b - a).max(1.0);
        if !(t > a + eps && t < b - eps) {
            return Err(BsplineError::BadParameter);
        }
        Ok((c.segment(a, t)?, c.segment(t, b)?))
    }

    /// The homogeneous Bezier pieces of the curve, one per non-empty knot
    /// span, in order: `(t0, t1, points)` with `p + 1` points each.
    pub(crate) fn bezier_hom(&self) -> Vec<(f64, f64, Vec<H<P>>)> {
        let c = self.to_clamped();
        let p = c.degree;
        let (all_knots, all) = (&c.knots, c.hom());
        let breaks = c.breaks();
        // Only what lies before the knot at hand is there yet, so that each
        // insertion moves the few points beside it, not the rest of the curve.
        let mut knots: Vec<f64> = Vec::with_capacity(breaks.len() * p + p + 2);
        let mut hp: Vec<H<P>> = Vec::with_capacity(breaks.len() * p + 1);
        let (mut knots_taken, mut taken) = (0, 0);
        for &u in &breaks[1..breaks.len() - 1] {
            let k = find_span(all_knots, p, all.len(), u);
            hp.extend_from_slice(&all[taken..=k]);
            knots.extend_from_slice(&all_knots[knots_taken..=k + p]);
            (taken, knots_taken) = (k + 1, k + p + 1);
            let there = all_knots[..=k].iter().rev().take_while(|&&x| x == u);
            for _ in there.count()..p {
                insert_once(&mut knots, &mut hp, p, u);
            }
        }
        hp.extend_from_slice(&all[taken..]);
        (0..breaks.len() - 1)
            .map(|j| (breaks[j], breaks[j + 1], hp[j * p..=j * p + p].to_vec()))
            .collect()
    }

    /// The Bezier segments of the curve, one per non-empty knot span, each
    /// a single-span clamped curve over its span.
    pub fn bezier_segments(&self) -> Vec<Self> {
        let p = self.degree;
        let rational = self.is_rational();
        self.bezier_hom()
            .into_iter()
            .filter_map(|(t0, t1, hp)| {
                let knots = (0..2 * p + 2)
                    .map(|i| if i <= p { t0 } else { t1 })
                    .collect();
                Bspline::from_hom(p, knots, &hp, rational, false).ok()
            })
            .collect()
    }

    /// The same curve with its degree raised by `times`: every knot keeps
    /// its continuity (inner multiplicities grow by `times`). The control
    /// points of the elevated knot vector are found by collocation at its
    /// Greville abscissae in homogeneous coordinates (the elevated curve is
    /// in that spline space, so this is exact up to rounding).
    pub fn elevate(&self, times: usize) -> Result<Self, BsplineError> {
        if times == 0 {
            return Ok(self.clone());
        }
        let c = self.to_clamped();
        let p = c.degree;
        let q = p + times;
        if q > MAX_DEGREE {
            return Err(BsplineError::BadDegree { degree: q });
        }
        let breaks = c.breaks();
        let mut knots = vec![breaks[0]; q + 1];
        for &u in &breaks[1..breaks.len() - 1] {
            let s = c.knots.iter().filter(|&&k| k == u).count();
            knots.extend(std::iter::repeat_n(u, s + times));
        }
        knots.extend(std::iter::repeat_n(breaks[breaks.len() - 1], q + 1));
        let n = knots.len() - q - 1;
        let mut a = vec![vec![0.0; n]; n];
        let mut rhs = Vec::with_capacity(n);
        for (i, row) in a.iter_mut().enumerate() {
            let xi = knots[i + 1..=i + q].iter().sum::<f64>() / q as f64;
            let span = find_span(&knots, q, n, xi);
            let b = basis_values(&knots, q, span, xi);
            for r in 0..=q {
                row[span - q + r] = b[r];
            }
            let xi = c.normalize(xi);
            rhs.push(c.hom_ders(c.span(xi), xi)[0].coords());
        }
        let sol = solve(a, rhs)?;
        let hp: Vec<H<P>> = sol.iter().map(H::from_coords).collect();
        Bspline::from_hom(q, knots, &hp, c.is_rational(), false)
    }

    /// The curve run backwards: `C̃(t) = C(a + b − t)` over the same domain
    /// `[a, b]`. Periodic curves stay periodic.
    pub fn reversed(&self) -> Self {
        let [a, b] = self.domain();
        let mut knots: Vec<f64> = self.knots.iter().rev().map(|&k| a + b - k).collect();
        // Keep the domain ends bit-exact.
        let (p, n) = (self.degree, self.points.len());
        knots[p] = a;
        knots[n] = b;
        if !self.periodic {
            for k in &mut knots[..p] {
                *k = a;
            }
            for k in &mut knots[n..] {
                *k = b;
            }
        }
        let points = self.points.iter().rev().copied().collect();
        let weights = self
            .weights
            .as_ref()
            .map(|w| w.iter().rev().copied().collect());
        let made = if self.periodic {
            Bspline::new_periodic(self.degree, knots, points, weights)
        } else {
            Bspline::new(self.degree, knots, points, weights)
        };
        made.unwrap_or_else(|_| self.clone())
    }
}

/// Solves `A x = b` for several right-hand sides (Gaussian elimination with
/// partial pivoting). `Singular` when a pivot vanishes relative to its row.
pub(crate) fn solve(
    mut a: Vec<Vec<f64>>,
    mut b: Vec<[f64; 4]>,
) -> Result<Vec<[f64; 4]>, BsplineError> {
    let n = a.len();
    let scale: Vec<f64> = a
        .iter()
        .map(|r| r.iter().fold(0.0f64, |m, v| m.max(v.abs())))
        .collect();
    if scale.iter().any(|&s| s == 0.0 || !s.is_finite()) {
        return Err(BsplineError::Singular);
    }
    for col in 0..n {
        let piv = (col..n)
            .max_by(|&i, &j| (a[i][col].abs() / scale[i]).total_cmp(&(a[j][col].abs() / scale[j])))
            .unwrap_or(col);
        if a[piv][col].abs() <= 1e-13 * scale[piv] {
            return Err(BsplineError::Singular);
        }
        a.swap(col, piv);
        b.swap(col, piv);
        let (top, rest) = a.split_at_mut(col + 1);
        let pivot = &top[col];
        let (btop, brest) = b.split_at_mut(col + 1);
        let bp = btop[col];
        for (row, br) in rest.iter_mut().zip(brest.iter_mut()) {
            let f = row[col] / pivot[col];
            if f == 0.0 {
                continue;
            }
            for (x, &pv) in row[col..].iter_mut().zip(&pivot[col..]) {
                *x -= f * pv;
            }
            for (x, &pv) in br.iter_mut().zip(&bp) {
                *x -= f * pv;
            }
        }
    }
    let mut x = vec![[0.0; 4]; n];
    for r in (0..n).rev() {
        let mut v = b[r];
        for c in r + 1..n {
            for k in 0..4 {
                v[k] -= a[r][c] * x[c][k];
            }
        }
        for vk in &mut v {
            *vk /= a[r][r];
        }
        x[r] = v;
    }
    Ok(x)
}

/// Largest system [`solve_sparse`] falls back to the dense solver for.
const DENSE_LIMIT: usize = 1500;

/// Solves `A x = b` for a sparse `A` given as rows of `(column, value)`:
/// the collocation matrices of interpolation, banded or cyclic banded with
/// a few non-zeros per row. Gaussian elimination in the given order without
/// pivoting (collocation matrices of B-splines are totally positive, so this
/// is stable for open curves; fill-in stays within the band and the wrapped
/// columns). When a pivot vanishes or the residual is not small, the dense
/// solver with pivoting takes over (up to `DENSE_LIMIT` unknowns).
pub(crate) fn solve_sparse(
    rows: Vec<Vec<(usize, f64)>>,
    b: Vec<[f64; 4]>,
) -> Result<Vec<[f64; 4]>, BsplineError> {
    use std::collections::BTreeMap;
    let n = rows.len();
    let dense = |rows: &[Vec<(usize, f64)>], b: &[[f64; 4]]| {
        if n > DENSE_LIMIT {
            return Err(BsplineError::Singular);
        }
        let mut a = vec![vec![0.0; n]; n];
        for (i, r) in rows.iter().enumerate() {
            for &(c, v) in r {
                a[i][c] += v;
            }
        }
        solve(a, b.to_vec())
    };
    let mut m: Vec<BTreeMap<usize, f64>> = rows
        .iter()
        .map(|r| {
            let mut row = BTreeMap::new();
            for &(c, v) in r {
                *row.entry(c).or_insert(0.0) += v;
            }
            row
        })
        .collect();
    let scale: Vec<f64> = m
        .iter()
        .map(|r| r.values().fold(0.0f64, |s, v| s.max(v.abs())))
        .collect();
    if scale.iter().any(|&s| s == 0.0 || !s.is_finite()) {
        return Err(BsplineError::Singular);
    }
    // Rows holding a non-zero in each column below the diagonal.
    let mut below: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, r) in m.iter().enumerate() {
        for &c in r.keys() {
            if c < i {
                below[c].push(i);
            }
        }
    }
    let mut y = b.clone();
    for col in 0..n {
        let piv = m[col].get(&col).copied().unwrap_or(0.0);
        if piv.abs() <= 1e-10 * scale[col] {
            return dense(&rows, &b);
        }
        let pivot_row: Vec<(usize, f64)> = m[col].range(col + 1..).map(|(&c, &v)| (c, v)).collect();
        let targets = std::mem::take(&mut below[col]);
        for r in targets {
            let Some(v) = m[r].remove(&col) else {
                continue;
            };
            let f = v / piv;
            if f == 0.0 {
                continue;
            }
            for &(c, pv) in &pivot_row {
                let row = &mut m[r];
                if !row.contains_key(&c) && c < r {
                    below[c].push(r);
                }
                *row.entry(c).or_insert(0.0) -= f * pv;
            }
            let yc = y[col];
            for k in 0..4 {
                y[r][k] -= f * yc[k];
            }
        }
    }
    let mut x = vec![[0.0; 4]; n];
    for r in (0..n).rev() {
        let mut v = y[r];
        for (&c, &a) in m[r].range(r + 1..) {
            for k in 0..4 {
                v[k] -= a * x[c][k];
            }
        }
        let d = m[r][&r];
        for vk in &mut v {
            *vk /= d;
        }
        x[r] = v;
    }
    // Residual check against the original rows.
    let size = b
        .iter()
        .flat_map(|v| v.iter())
        .fold(0.0f64, |s, v| s.max(v.abs()))
        .max(1e-300);
    for (i, r) in rows.iter().enumerate() {
        for k in 0..4 {
            let got: f64 = r.iter().map(|&(c, v)| v * x[c][k]).sum();
            if !got.is_finite() || (got - b[i][k]).abs() > 1e-9 * size {
                return dense(&rows, &b);
            }
        }
    }
    Ok(x)
}
