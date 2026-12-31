// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small full matrices of complex numbers: products, solutions of equations
//! by elimination, and eigenvalues (G. Golub, C. Van Loan, Matrix
//! Computations, 3.4 and 7.4 to 7.6).

use crate::error::OpticsError;
use kangal_response::Complex;

const ZERO: Complex = Complex::ZERO;
const ONE: Complex = Complex::ONE;

/// Square, row by row.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Matrix {
    pub n: usize,
    v: Vec<Complex>,
}

fn unsolved(what: &str) -> OpticsError {
    OpticsError::Search(format!("the waves in the grooves: {what}"))
}

impl Matrix {
    pub fn of(n: usize, at: impl Fn(usize, usize) -> Complex) -> Matrix {
        let v = (0..n * n).map(|i| at(i / n, i % n)).collect();
        Matrix { n, v }
    }

    pub fn diagonal(d: &[Complex]) -> Matrix {
        Matrix::of(d.len(), |i, k| if i == k { d[i] } else { ZERO })
    }

    pub fn one(n: usize) -> Matrix {
        Matrix::of(n, |i, k| if i == k { ONE } else { ZERO })
    }

    pub fn at(&self, i: usize, k: usize) -> Complex {
        self.v[i * self.n + k]
    }

    fn set(&mut self, i: usize, k: usize, v: Complex) {
        self.v[i * self.n + k] = v;
    }

    pub fn times(&self, o: &Matrix) -> Matrix {
        let n = self.n;
        let mut out = vec![ZERO; n * n];
        for i in 0..n {
            for j in 0..n {
                let a = self.at(i, j);
                for (to, b) in out[i * n..][..n].iter_mut().zip(&o.v[j * n..][..n]) {
                    *to += a * *b;
                }
            }
        }
        Matrix { n, v: out }
    }

    /// Each row times its number.
    pub fn rows_times(&self, d: &[Complex]) -> Matrix {
        Matrix::of(self.n, |i, k| d[i] * self.at(i, k))
    }

    /// Each column times its number.
    pub fn columns_times(&self, d: &[Complex]) -> Matrix {
        Matrix::of(self.n, |i, k| self.at(i, k) * d[k])
    }

    pub fn plus(&self, o: &Matrix) -> Matrix {
        Matrix::of(self.n, |i, k| self.at(i, k) + o.at(i, k))
    }

    pub fn minus(&self, o: &Matrix) -> Matrix {
        Matrix::of(self.n, |i, k| self.at(i, k) - o.at(i, k))
    }

    pub fn on(&self, x: &[Complex]) -> Vec<Complex> {
        let row = |i: usize| {
            let own = self.v[i * self.n..][..self.n].iter().zip(x);
            own.fold(ZERO, |s, (a, b)| s + *a * *b)
        };
        (0..self.n).map(row).collect()
    }

    /// `X` of `self·X = right`.
    pub fn solved(&self, right: &Matrix) -> Result<Matrix, OpticsError> {
        let n = self.n;
        let (mut a, mut b) = (self.clone(), right.clone());
        for c in 0..n {
            let size = |r: usize, a: &Matrix| a.at(r, c).amplitude();
            let best = (c..n).max_by(|p, q| size(*p, &a).total_cmp(&size(*q, &a)));
            let best = best.unwrap_or(c);
            let pivot = a.at(best, c);
            if !(pivot.amplitude() > 0.0 && pivot.is_finite()) {
                return Err(unsolved("their equations have no answer"));
            }
            for k in 0..n {
                a.v.swap(best * n + k, c * n + k);
                b.v.swap(best * n + k, c * n + k);
            }
            let by = ONE / pivot;
            for r in c + 1..n {
                let f = a.at(r, c) * by;
                if f == ZERO {
                    continue;
                }
                a.take(r, c, f, c);
                b.take(r, c, f, 0);
            }
        }
        for c in (0..n).rev() {
            let by = ONE / a.at(c, c);
            for k in 0..n {
                let v = b.at(c, k) * by;
                b.set(c, k, v);
            }
            for r in 0..c {
                let f = a.at(r, c);
                b.take(r, c, f, 0);
            }
        }
        Ok(b)
    }

    /// Row `r` less `f` times row `c`, from column `from` on. `r` is not `c`.
    fn take(&mut self, r: usize, c: usize, f: Complex, from: usize) {
        for k in from..self.n {
            let v = self.at(r, k) - f * self.at(c, k);
            self.set(r, k, v);
        }
    }

    pub fn inverse(&self) -> Result<Matrix, OpticsError> {
        self.solved(&Matrix::one(self.n))
    }

    /// The eigenvalues, and a matrix whose columns are their vectors.
    pub fn eigen(&self) -> Result<(Vec<Complex>, Matrix), OpticsError> {
        let (mut a, mut z) = self.nearly_upper();
        triangular(&mut a, &mut z)?;
        Ok(vectors(&a, &z))
    }

    /// A like matrix with zeros below the line under its diagonal, and the
    /// turns that lead to it (A. Householder).
    fn nearly_upper(&self) -> (Matrix, Matrix) {
        let n = self.n;
        let (mut a, mut z) = (self.clone(), Matrix::one(n));
        for c in 0..n.saturating_sub(2) {
            let mut x: Vec<Complex> = (c + 1..n).map(|r| a.at(r, c)).collect();
            let square = |x: &[Complex]| x.iter().map(|v| v.along(*v)).sum::<f64>();
            let size = square(&x).sqrt();
            if size == 0.0 {
                continue;
            }
            let first = x[0].amplitude();
            let way = if first > 0.0 {
                x[0] * (1.0 / first)
            } else {
                ONE
            };
            x[0] += way * size;
            let by = 2.0 / square(&x);
            for k in 0..n {
                let own =
                    (x.iter().zip(c + 1..n)).fold(ZERO, |s, (v, r)| s + v.conjugate() * a.at(r, k));
                for (v, r) in x.iter().zip(c + 1..n) {
                    let now = a.at(r, k) - *v * own * by;
                    a.set(r, k, now);
                }
            }
            for m in [&mut a, &mut z] {
                for r in 0..n {
                    let own = (x.iter().zip(c + 1..n)).fold(ZERO, |s, (v, k)| s + m.at(r, k) * *v);
                    for (v, k) in x.iter().zip(c + 1..n) {
                        let now = m.at(r, k) - own * v.conjugate() * by;
                        m.set(r, k, now);
                    }
                }
            }
        }
        (a, z)
    }

    /// Columns `k` and `k + 1` of the first `rows` rows, turned.
    fn turn_columns(&mut self, k: usize, rows: usize, [c, s]: [Complex; 2]) {
        for r in 0..rows {
            let (p, q) = (self.at(r, k), self.at(r, k + 1));
            self.set(r, k, p * c + q * s);
            self.set(r, k + 1, q * c.conjugate() - p * s.conjugate());
        }
    }
}

/// Rounds without an eigenvalue found before it is given up.
const ROUNDS: usize = 60;

/// The number to shift by: the eigenvalue of the last two rows that is
/// nearer to the last number (J. Wilkinson).
fn shift(a: &Matrix, hi: usize, round: usize) -> Complex {
    let (p, q) = (a.at(hi - 1, hi - 1), a.at(hi - 1, hi));
    let (r, d) = (a.at(hi, hi - 1), a.at(hi, hi));
    if round % 10 == 0 {
        // Out of a circle it runs in.
        return d + Complex::from(r.amplitude());
    }
    let half = (p - d) * 0.5;
    let root = (half * half + q * r).root();
    let (sum, less) = (half + root, half - root);
    let by = if sum.amplitude() >= less.amplitude() {
        sum
    } else {
        less
    };
    if by == ZERO {
        d
    } else {
        d - q * r / by
    }
}

/// Makes `a` upper triangular by turns, which go into `z` too (J. Francis).
fn triangular(a: &mut Matrix, z: &mut Matrix) -> Result<(), OpticsError> {
    let n = a.n;
    let all: f64 = a.v.iter().map(|v| v.amplitude()).sum();
    if !all.is_finite() {
        return Err(unsolved("a number is too large"));
    }
    let (mut hi, mut round) = (n.saturating_sub(1), 0);
    while hi > 0 {
        let mut lo = hi;
        while lo > 0 {
            let near = a.at(lo - 1, lo - 1).amplitude() + a.at(lo, lo).amplitude();
            let near = if near > 0.0 { near } else { all };
            if a.at(lo, lo - 1).amplitude() <= f64::EPSILON * near {
                a.set(lo, lo - 1, ZERO);
                break;
            }
            lo -= 1;
        }
        if lo == hi {
            hi -= 1;
            round = 0;
            continue;
        }
        round += 1;
        if round > ROUNDS {
            return Err(unsolved("their eigenvalues are not found"));
        }
        let by = shift(a, hi, round);
        let moved = |a: &mut Matrix, by: Complex| {
            for i in lo..=hi {
                let v = a.at(i, i) + by;
                a.set(i, i, v);
            }
        };
        moved(a, -by);
        let mut turns = Vec::with_capacity(hi - lo);
        for k in lo..hi {
            let (x, y) = (a.at(k, k), a.at(k + 1, k));
            let size = x.amplitude().hypot(y.amplitude());
            let [c, s] = if size > 0.0 {
                [x * (1.0 / size), y * (1.0 / size)]
            } else {
                [ONE, ZERO]
            };
            turns.push([c, s]);
            for j in k..n {
                let (p, q) = (a.at(k, j), a.at(k + 1, j));
                a.set(k, j, c.conjugate() * p + s.conjugate() * q);
                a.set(k + 1, j, c * q - s * p);
            }
        }
        for (k, turn) in (lo..hi).zip(turns) {
            a.turn_columns(k, (k + 2).min(hi + 1), turn);
            z.turn_columns(k, n, turn);
        }
        moved(a, by);
    }
    Ok(())
}

/// The eigenvalues on the diagonal of the triangle `a`, and their vectors
/// turned back by `z`.
fn vectors(a: &Matrix, z: &Matrix) -> (Vec<Complex>, Matrix) {
    let n = a.n;
    let all: f64 = a.v.iter().map(|v| v.amplitude()).sum();
    let least = f64::EPSILON * all.max(f64::MIN_POSITIVE);
    let values: Vec<Complex> = (0..n).map(|i| a.at(i, i)).collect();
    let mut x = Matrix::of(n, |_, _| ZERO);
    for k in 0..n {
        x.set(k, k, ONE);
        for i in (0..k).rev() {
            let sum = (i + 1..=k).fold(ZERO, |s, j| s + a.at(i, j) * x.at(j, k));
            let apart = values[k] - values[i];
            let apart = if apart.amplitude() < least {
                Complex::from(least)
            } else {
                apart
            };
            x.set(i, k, sum / apart);
        }
    }
    let mut out = z.times(&x);
    for k in 0..n {
        let size = (0..n).map(|r| out.at(r, k).along(out.at(r, k)));
        let by = 1.0 / size.sum::<f64>().sqrt();
        for r in 0..n {
            let v = out.at(r, k) * by;
            out.set(r, k, v);
        }
    }
    (values, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Random;

    fn some(n: usize, seed: u64) -> Matrix {
        let random = std::cell::RefCell::new(Random::new(seed));
        Matrix::of(n, |_, _| {
            let mut r = random.borrow_mut();
            Complex::new(r.either(), r.either())
        })
    }

    fn farthest(a: &Matrix, b: &Matrix) -> f64 {
        let off = a.v.iter().zip(&b.v).map(|(a, b)| (*a - *b).amplitude());
        off.fold(f64::NEG_INFINITY, f64::max)
    }

    #[test]
    fn a_matrix_times_its_vectors_is_the_vectors_times_their_values() {
        for (n, seed) in [(1, 1), (2, 2), (5, 3), (24, 4)] {
            let a = some(n, seed);
            let (values, x) = a.eigen().unwrap();
            let off = farthest(&a.times(&x), &x.columns_times(&values));
            assert!(off < 1e-11, "{n}: {off}");
        }
        // Two alike are no trouble where nothing links them.
        let d: Vec<Complex> = [4.0, 1.0, 0.0, 1.0, 4.0].map(Complex::from).to_vec();
        let d = Matrix::diagonal(&d);
        let (values, x) = d.eigen().unwrap();
        assert_eq!(d.times(&x), x.columns_times(&values));
    }

    #[test]
    fn a_solution_fulfils_its_equations() {
        let (a, b) = (some(12, 7), some(12, 8));
        let x = a.solved(&b).unwrap();
        assert!(farthest(&a.times(&x), &b) < 1e-12);
        let nothing = Matrix::of(3, |_, _| ZERO);
        assert!(nothing.inverse().is_err());
    }
}
