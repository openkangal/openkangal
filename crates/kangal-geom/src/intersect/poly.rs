// SPDX-License-Identifier: AGPL-3.0-or-later
//! Real polynomials and the isolation of their real roots on an interval.
//!
//! Roots are isolated by **derivative recursion**: between two consecutive
//! real roots of `p'` the polynomial is monotone, so it has at most one root
//! there, found by bisection on a sign change. This finds every simple root in
//! the interval (no missed roots, no starting guesses, no convergence
//! failures) and also returns the local extrema of `p` (the roots of `p'`),
//! where the callers look for even-order (tangent) roots that do not change
//! sign. The degrees used by the kernel are at most 8.

/// `c[0] + c[1]·x + c[2]·x² + …`
#[derive(Clone, Debug, PartialEq)]
pub struct Poly(pub Vec<f64>);

impl Poly {
    pub fn constant(c: f64) -> Poly {
        Poly(vec![c])
    }

    /// `a + b·x`
    pub fn linear(a: f64, b: f64) -> Poly {
        Poly(vec![a, b])
    }

    /// `a + b·x + c·x²`
    pub fn quadratic(a: f64, b: f64, c: f64) -> Poly {
        Poly(vec![a, b, c])
    }

    /// Degree after dropping exactly zero leading coefficients (0 for the
    /// zero polynomial).
    pub fn degree(&self) -> usize {
        self.0.iter().rposition(|&c| c != 0.0).unwrap_or(0)
    }

    pub fn eval(&self, x: f64) -> f64 {
        self.0.iter().rev().fold(0.0, |acc, &c| acc * x + c)
    }

    pub fn derivative(&self) -> Poly {
        if self.0.len() <= 1 {
            return Poly::constant(0.0);
        }
        Poly(
            self.0
                .iter()
                .enumerate()
                .skip(1)
                .map(|(i, &c)| c * i as f64)
                .collect(),
        )
    }

    pub fn add(&self, o: &Poly) -> Poly {
        let n = self.0.len().max(o.0.len());
        Poly(
            (0..n)
                .map(|i| self.0.get(i).unwrap_or(&0.0) + o.0.get(i).unwrap_or(&0.0))
                .collect(),
        )
    }

    pub fn sub(&self, o: &Poly) -> Poly {
        self.add(&o.scale(-1.0))
    }

    pub fn scale(&self, s: f64) -> Poly {
        Poly(self.0.iter().map(|c| c * s).collect())
    }

    pub fn mul(&self, o: &Poly) -> Poly {
        if self.0.is_empty() || o.0.is_empty() {
            return Poly::constant(0.0);
        }
        let mut out = vec![0.0; self.0.len() + o.0.len() - 1];
        for (i, a) in self.0.iter().enumerate() {
            for (j, b) in o.0.iter().enumerate() {
                out[i + j] += a * b;
            }
        }
        Poly(out)
    }

    /// Largest absolute coefficient (the scale of the polynomial).
    pub fn norm(&self) -> f64 {
        self.0.iter().fold(0.0, |m, c| m.max(c.abs()))
    }
}

/// The real roots of `p` in `[lo, hi]` (sorted, without duplicates) and the
/// local extrema of `p` strictly inside (the roots of `p'`). The zero
/// polynomial has no isolated roots: both lists are empty, the caller must
/// treat it as "identically zero".
pub fn roots_and_extrema(p: &Poly, lo: f64, hi: f64) -> (Vec<f64>, Vec<f64>) {
    if lo > hi || !lo.is_finite() || !hi.is_finite() {
        return (Vec::new(), Vec::new());
    }
    let n = p.degree();
    if n == 0 {
        return (Vec::new(), Vec::new());
    }
    let p = Poly(p.0[..=n].to_vec());
    let extrema = if n >= 2 {
        roots_rec(&p.derivative(), lo, hi)
    } else {
        Vec::new()
    };
    let roots = roots_on_monotone_pieces(&p, lo, hi, &extrema);
    let extrema = extrema.into_iter().filter(|&x| x > lo && x < hi).collect();
    (roots, extrema)
}

/// The real roots of `p` in `[lo, hi]`.
pub fn roots_in(p: &Poly, lo: f64, hi: f64) -> Vec<f64> {
    roots_and_extrema(p, lo, hi).0
}

fn roots_rec(p: &Poly, lo: f64, hi: f64) -> Vec<f64> {
    let n = p.degree();
    if n == 0 {
        // The zero polynomial (an identically flat derivative) or a nonzero
        // constant: no isolated roots.
        return Vec::new();
    }
    let p = Poly(p.0[..=n].to_vec());
    if n == 1 {
        let x = -p.0[0] / p.0[1];
        return if x.is_finite() && x >= lo && x <= hi {
            vec![x]
        } else {
            Vec::new()
        };
    }
    let crit = roots_rec(&p.derivative(), lo, hi);
    roots_on_monotone_pieces(&p, lo, hi, &crit)
}

/// Roots of `p` on `[lo, hi]` given the sorted critical points `crit`
/// (between consecutive knots `p` is monotone).
fn roots_on_monotone_pieces(p: &Poly, lo: f64, hi: f64, crit: &[f64]) -> Vec<f64> {
    let mut knots = Vec::with_capacity(crit.len() + 2);
    knots.push(lo);
    knots.extend(crit.iter().copied().filter(|&x| x > lo && x < hi));
    knots.push(hi);
    let mut out: Vec<f64> = Vec::new();
    let push = |x: f64, out: &mut Vec<f64>| {
        if out.last().is_none_or(|&l| x > l) {
            out.push(x);
        }
    };
    for w in knots.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (fa, fb) = (p.eval(a), p.eval(b));
        if fa == 0.0 {
            push(a, &mut out);
            continue;
        }
        if fb == 0.0 {
            push(b, &mut out);
            continue;
        }
        if (fa < 0.0) != (fb < 0.0) {
            push(bisect(|x| p.eval(x), a, b, fa), &mut out);
        }
    }
    out
}

/// Root of `f` on `[a, b]` given `f(a) = fa` and a sign change; bisection to
/// the last representable bit.
pub fn bisect(f: impl Fn(f64) -> f64, mut a: f64, mut b: f64, mut fa: f64) -> f64 {
    for _ in 0..400 {
        let m = 0.5 * (a + b);
        if m <= a.min(b) || m >= a.max(b) {
            break;
        }
        let fm = f(m);
        if fm == 0.0 {
            return m;
        }
        if (fm < 0.0) == (fa < 0.0) {
            a = m;
            fa = fm;
        } else {
            b = m;
        }
    }
    0.5 * (a + b)
}

/// Minimum of `f` on `[a, b]` by golden-section search (exact for unimodal
/// `f`; a local minimum otherwise). Returns `(x, f(x))`, never worse than the
/// better end.
pub fn golden_min(f: impl Fn(f64) -> f64, a: f64, b: f64, iters: usize) -> (f64, f64) {
    let g = 0.5 * (5f64.sqrt() - 1.0);
    let (a0, b0) = (a.min(b), a.max(b));
    let (mut a, mut b) = (a0, b0);
    let (fa0, fb0) = (f(a), f(b));
    let mut c = b - g * (b - a);
    let mut d = a + g * (b - a);
    let (mut fc, mut fd) = (f(c), f(d));
    for _ in 0..iters {
        if b - a <= f64::EPSILON * (a.abs() + b.abs()).max(1e-300) {
            break;
        }
        if fc < fd {
            b = d;
            d = c;
            fd = fc;
            c = b - g * (b - a);
            fc = f(c);
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + g * (b - a);
            fd = f(d);
        }
    }
    let (mut x, mut fx) = if fc < fd { (c, fc) } else { (d, fd) };
    if fa0 < fx {
        x = a0;
        fx = fa0;
    }
    if fb0 < fx {
        x = b0;
        fx = fb0;
    }
    (x, fx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::tests::Lcg;

    fn from_roots(roots: &[f64], lead: f64) -> Poly {
        roots
            .iter()
            .fold(Poly::constant(lead), |p, &r| p.mul(&Poly::linear(-r, 1.0)))
    }

    #[test]
    fn finds_all_roots_of_random_polynomials() {
        let mut rng = Lcg(5);
        for _ in 0..500 {
            let n = 1 + (rng.next() * 8.0) as usize;
            let mut roots: Vec<f64> = (0..n).map(|_| rng.range(-10.0, 10.0)).collect();
            roots.sort_by(f64::total_cmp);
            // Keep the roots separated so that they are well conditioned.
            roots.dedup_by(|a, b| (*a - *b).abs() < 0.05);
            let p = from_roots(&roots, rng.range(0.5, 3.0));
            let found = roots_in(&p, -11.0, 11.0);
            assert_eq!(found.len(), roots.len(), "{roots:?} vs {found:?}");
            for (a, b) in found.iter().zip(&roots) {
                assert!((a - b).abs() < 1e-7, "{roots:?} vs {found:?}");
            }
        }
    }

    #[test]
    fn double_roots_show_up_as_extrema() {
        // (x − 1)²(x + 2): the double root does not change sign.
        let p = from_roots(&[1.0, 1.0, -2.0], 1.0);
        let (roots, extrema) = roots_and_extrema(&p, -5.0, 5.0);
        assert!(roots.iter().any(|r| (r + 2.0).abs() < 1e-12));
        assert!(extrema.iter().any(|e| (e - 1.0).abs() < 1e-7));
    }

    #[test]
    fn degenerate_inputs() {
        assert!(roots_in(&Poly::constant(0.0), -1.0, 1.0).is_empty());
        assert!(roots_in(&Poly::constant(2.0), -1.0, 1.0).is_empty());
        assert!(roots_in(&Poly(vec![]), -1.0, 1.0).is_empty());
        assert!(roots_in(&Poly::linear(1.0, 1.0), 1.0, -1.0).is_empty());
        assert!(roots_in(&Poly::linear(1.0, 1.0), f64::NAN, 1.0).is_empty());
        // Leading coefficient zero: still linear.
        let r = roots_in(&Poly(vec![-1.0, 1.0, 0.0, 0.0]), -5.0, 5.0);
        assert_eq!(r.len(), 1);
        assert!((r[0] - 1.0).abs() < 1e-15);
        // Root exactly at an end.
        assert_eq!(roots_in(&Poly::linear(-1.0, 1.0), 1.0, 2.0), vec![1.0]);
    }

    #[test]
    fn golden_finds_minimum() {
        let (x, fx) = golden_min(|x| (x - 0.3) * (x - 0.3) + 1.0, -2.0, 2.0, 100);
        assert!((x - 0.3).abs() < 1e-7 && (fx - 1.0).abs() < 1e-12);
        let (x, _) = golden_min(|x| x, -2.0, 2.0, 100);
        assert_eq!(x, -2.0);
    }
}
