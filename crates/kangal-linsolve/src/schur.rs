// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Schur form `A = Z T Zᴴ` of a small full complex matrix: `T` upper
//! triangular with the eigenvalues on its diagonal, in any order wanted. By
//! single shifts chased down the subdiagonal (J. G. F. Francis 1961; see
//! G. H. Golub and C. F. Van Loan, Matrix Computations). Design:
//! `docs/design/simulation-core.md`, "Motions with damping".

use crate::SolveError;
use faer::c64;

/// Steps for one eigenvalue at most.
const STEPS: usize = 60;
/// After so many steps without one a shift of another kind is tried.
const STUCK: usize = 10;

const ONE: c64 = c64 { re: 1.0, im: 0.0 };

pub(crate) struct Schur {
    size: usize,
    /// Both by columns.
    t: Vec<c64>,
    z: Vec<c64>,
}

impl Schur {
    /// Of `a`, `size` by `size` numbers by columns.
    pub fn of(a: Vec<c64>, size: usize) -> Result<Schur, SolveError> {
        if a.len() != size * size {
            return Err(SolveError::Shape);
        }
        if !a.iter().all(|v| v.is_finite()) {
            return Err(SolveError::NoConvergence(f64::INFINITY));
        }
        let mut z = vec![c64::default(); size * size];
        (0..size).for_each(|i| z[i * size + i] = ONE);
        let mut out = Schur { size, t: a, z };
        out.flatten();
        out.split()?;
        Ok(out)
    }

    fn get(&self, i: usize, j: usize) -> c64 {
        self.t[j * self.size + i]
    }

    pub fn value(&self, k: usize) -> c64 {
        self.get(k, k)
    }

    /// Entry of `Z`.
    pub fn turned(&self, i: usize, j: usize) -> c64 {
        self.z[j * self.size + i]
    }

    /// Entry of `T`; nothing below its diagonal.
    pub fn triangle(&self, i: usize, j: usize) -> c64 {
        if i > j {
            c64::default()
        } else {
            self.get(i, j)
        }
    }

    /// Turns rows and columns `k` and `k + 1` so that the vector `(a, b)` in
    /// these rows becomes `(r, 0)`.
    fn turn(&mut self, k: usize, a: c64, b: c64) {
        let r = a.norm().hypot(b.norm());
        if !(r > 0.0) || b.norm() == 0.0 {
            return;
        }
        let (c, s) = (a * (1.0 / r), b * (1.0 / r));
        let n = self.size;
        for column in self.t.chunks_exact_mut(n) {
            let (x, y) = (column[k], column[k + 1]);
            column[k] = c.conj() * x + s.conj() * y;
            column[k + 1] = c * y - s * x;
        }
        for m in [&mut self.t, &mut self.z] {
            let (left, right) = m[k * n..(k + 2) * n].split_at_mut(n);
            for (x, y) in left.iter_mut().zip(right) {
                let (a, b) = (*x, *y);
                *x = a * c + b * s;
                *y = b * c.conj() - a * s.conj();
            }
        }
    }

    /// Takes away everything more than one below the diagonal.
    fn flatten(&mut self) {
        let n = self.size;
        for j in 0..n.saturating_sub(2) {
            for i in (j + 2..n).rev() {
                self.turn(i - 1, self.get(i - 1, j), self.get(i, j));
                self.t[j * n + i] = c64::default();
            }
        }
    }

    /// Takes away what is left below the diagonal.
    fn split(&mut self) -> Result<(), SolveError> {
        let n = self.size;
        let whole = self.t.iter().map(|v| v.norm()).fold(0.0, f64::max);
        let mut last = n.saturating_sub(1);
        let mut steps = 0;
        while last > 0 {
            // The part that still hangs together begins at `first`.
            let mut first = last;
            while first > 0 {
                let own = self.get(first, first - 1).norm();
                let beside = self.value(first - 1).norm() + self.value(first).norm();
                let beside = if beside > 0.0 { beside } else { whole };
                if own <= f64::EPSILON * beside {
                    self.t[(first - 1) * n + first] = c64::default();
                    break;
                }
                first -= 1;
            }
            if first == last {
                last -= 1;
                steps = 0;
                continue;
            }
            steps += 1;
            if steps > STEPS {
                return Err(SolveError::NoConvergence(
                    self.get(last, last - 1).norm() / whole,
                ));
            }
            let shift = self.shift(last, steps % STUCK == 0);
            self.turn(first, self.value(first) - shift, self.get(first + 1, first));
            for k in first + 1..last {
                self.turn(k, self.get(k, k - 1), self.get(k + 1, k - 1));
                self.t[(k - 1) * n + k + 1] = c64::default();
            }
        }
        Ok(())
    }

    /// The eigenvalue of the two last rows that is nearer to the last entry.
    fn shift(&self, last: usize, other: bool) -> c64 {
        let (a, b) = (self.value(last - 1), self.get(last - 1, last));
        let (c, d) = (self.get(last, last - 1), self.value(last));
        if other {
            return d + c64::new(c.norm(), 0.0);
        }
        let half = (a - d) * 0.5;
        let root = (half * half + b * c).sqrt();
        let (plus, minus) = (half + root, half - root);
        let below = if plus.norm() >= minus.norm() {
            plus
        } else {
            minus
        };
        if below.norm() > 0.0 {
            d - b * c / below
        } else {
            d
        }
    }

    /// Brings the eigenvalues into falling order of `key`.
    pub fn sort(&mut self, key: impl Fn(c64) -> f64) {
        let n = self.size;
        for k in 0..n {
            let keys = (k..n).map(|i| key(self.value(i)));
            let most = keys.enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
            let at = k + most.map_or(0, |m| m.0);
            for i in (k..at).rev() {
                // The eigenvector of the second one in these two rows.
                let along = [self.get(i, i + 1), self.value(i + 1) - self.value(i)];
                self.turn(i, along[0], along[1]);
                self.t[i * n + i + 1] = c64::default();
            }
        }
    }

    /// The eigenvector of value `k`, of length 1, by the columns of `Z`.
    pub fn vector(&self, k: usize) -> Vec<c64> {
        let whole = self.t.iter().map(|v| v.norm()).fold(0.0, f64::max);
        let least = f64::EPSILON * whole.max(f64::MIN_POSITIVE);
        let own = self.value(k);
        let mut x = vec![c64::default(); self.size];
        x[k] = ONE;
        for j in (0..k).rev() {
            let mut sum = c64::default();
            for (i, x) in x.iter().enumerate().take(k + 1).skip(j + 1) {
                sum += self.get(j, i) * *x;
            }
            let mut below = own - self.value(j);
            if below.norm() < least {
                below = c64::new(least, 0.0);
            }
            x[j] = sum / below;
        }
        let length = x.iter().map(|v| v.norm_sqr()).sum::<f64>().sqrt();
        x.iter_mut().for_each(|v| *v *= 1.0 / length);
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn random(n: usize) -> Vec<c64> {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        };
        (0..n * n).map(|_| c64::new(next(), next())).collect()
    }

    /// `A x = l x` for every vector, whatever the order.
    #[test]
    fn every_value_has_its_vector() {
        for n in [1, 2, 3, 12, 40] {
            let a = random(n);
            let mut own = Schur::of(a.clone(), n).unwrap();
            own.sort(|v| v.norm());
            for k in 0..n {
                if k > 0 {
                    assert!(own.value(k - 1).norm() >= own.value(k).norm() - 1e-10);
                }
                let y = own.vector(k);
                let x: Vec<c64> = (0..n)
                    .map(|i| {
                        let each = y.iter().enumerate().map(|(j, y)| own.turned(i, j) * *y);
                        each.fold(c64::default(), |s, v| s + v)
                    })
                    .collect();
                for i in 0..n {
                    let ax = (0..n).fold(c64::default(), |s, j| s + a[j * n + i] * x[j]);
                    assert!((ax - own.value(k) * x[i]).norm() < 1e-10, "{n} {k} {i}");
                }
            }
        }
    }

    /// The roots of `x³ - 1`, from the matrix that turns three numbers round,
    /// whose usual shift is 0 and leads nowhere.
    #[test]
    fn a_matrix_that_only_turns_is_split() {
        let mut a = vec![c64::default(); 9];
        (a[1], a[5], a[6]) = (ONE, ONE, ONE);
        let own = Schur::of(a, 3).unwrap();
        for k in 0..3 {
            let v = own.value(k);
            assert!((v * v * v - ONE).norm() < 1e-12, "{v:?}");
        }
    }
}
