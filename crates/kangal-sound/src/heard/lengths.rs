// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fast Fourier transform for lengths that are products of small primes:
//! pieces of a sound that must last a certain time.

use kangal_linsolve::c64;
use std::f64::consts::TAU;

const PRIMES: [usize; 4] = [2, 3, 5, 7];

/// Has `n` no larger prime in it than 7?
fn is_smooth(mut n: usize) -> bool {
    for p in PRIMES {
        while n > 0 && n % p == 0 {
            n /= p;
        }
    }
    n == 1
}

/// The longest length up to `n` that is transformed fast.
pub(super) fn smooth(n: usize) -> usize {
    (1..=n).rev().find(|n| is_smooth(*n)).unwrap_or(1)
}

/// The turns of one length, made once.
pub(super) struct Turns(Vec<c64>);

impl Turns {
    /// `n`: of [`smooth`].
    pub(super) fn new(n: usize) -> Turns {
        let turn = |k: usize| c64::from_polar(1.0, -TAU * k as f64 / n as f64);
        Turns((0..n).map(turn).collect())
    }

    /// The transform with `e^(-j ...)` of `x`, which has the length of these.
    pub(super) fn transform(&self, x: &[c64]) -> Vec<c64> {
        assert_eq!(x.len(), self.0.len());
        let mut out = vec![c64::default(); x.len()];
        self.part(x, 1, &mut out);
        out
    }

    /// That of every `step`th value of `x` from its beginning on.
    fn part(&self, x: &[c64], step: usize, out: &mut [c64]) {
        let n = out.len();
        if n == 1 {
            out[0] = x[0];
            return;
        }
        let p = PRIMES.into_iter().find(|p| n % p == 0).unwrap_or(n);
        let size = n / p;
        for (i, own) in out.chunks_exact_mut(size).enumerate() {
            self.part(&x[i * step..], step * p, own);
        }
        let mut own = [c64::default(); 7];
        for k in 0..size {
            for (i, own) in own[..p].iter_mut().enumerate() {
                *own = out[i * size + k] * self.0[i * k * step];
            }
            for i in 0..p {
                let turn = |j: usize| self.0[(i * j % p) * size * step];
                out[i * size + k] = (0..p).map(|j| own[j] * turn(j)).sum();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_the_sum_it_stands_for() {
        assert_eq!([smooth(9600), smooth(8820), smooth(11)], [9600, 8820, 10]);
        for n in [1, 6, 35, 60, 84] {
            let x: Vec<c64> = (0..n)
                .map(|i| c64::new((i * i % 11) as f64, (3 * i % 7) as f64))
                .collect();
            let got = Turns::new(n).transform(&x);
            for (k, got) in got.iter().enumerate() {
                let turn = |i: usize| c64::from_polar(1.0, -TAU * (i * k) as f64 / n as f64);
                let known: c64 = x.iter().enumerate().map(|(i, v)| *v * turn(i)).sum();
                assert!((got - known).norm() < 1e-9, "{n} {k}: {got} {known}");
            }
        }
    }
}
