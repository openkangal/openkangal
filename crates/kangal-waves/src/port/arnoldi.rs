// SPDX-License-Identifier: AGPL-3.0-or-later
//! The largest eigenvalues of an operator that is neither symmetric nor
//! real, by the method of W. E. Arnoldi (Quart. Appl. Math. 9 (1951) 17),
//! started from several vectors so that equal eigenvalues are found.

use crate::vector::{NOTHING, ONE};
use crate::WaveError;
use faer::{c64, Mat};

/// Vectors it starts from.
const WIDTH: usize = 4;
/// What is left of a pair, relative to its eigenvalue.
const CONVERGED: f64 = 1e-9;
/// A vector that shrinks by this much is a combination of the others.
const DEPENDENT: f64 = 1e-11;

fn inner(a: &[c64], b: &[c64]) -> c64 {
    a.iter().zip(b).map(|(a, b)| a.conj() * *b).sum()
}

struct Basis {
    vectors: Vec<Vec<c64>>,
}

impl Basis {
    /// Adds what is new in `w`; gives its parts along the vectors.
    fn add(&mut self, mut w: Vec<c64>) -> Vec<c64> {
        let before = inner(&w, &w).re.sqrt();
        let mut parts = vec![NOTHING; self.vectors.len()];
        for _ in 0..2 {
            for (v, p) in self.vectors.iter().zip(&mut parts) {
                let c = inner(v, &w);
                *p += c;
                w.iter_mut().zip(v).for_each(|(w, v)| *w -= c * *v);
            }
        }
        let left = inner(&w, &w).re.sqrt();
        if left > DEPENDENT * before {
            w.iter_mut().for_each(|w| *w = *w / left);
            self.vectors.push(w);
            parts.push(ONE * left);
        }
        parts
    }
}

/// Up to `wanted` pairs with the largest eigenvalues that converged, from the
/// largest on. `operate` is the operator, for vectors of length `size`.
pub(super) fn largest(
    size: usize,
    wanted: usize,
    operate: &dyn Fn(&[c64]) -> Result<Vec<c64>, WaveError>,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<(c64, Vec<c64>)>, WaveError> {
    let mut seed = 7u64;
    let mut random = || {
        (0..size)
            .map(|_| {
                // SplitMix64: the same in every run.
                seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
                let mut x = seed;
                x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                ONE * ((x ^ (x >> 31)) as f64 / u64::MAX as f64 - 0.5)
            })
            .collect::<Vec<c64>>()
    };
    let mut basis = Basis {
        vectors: Vec::new(),
    };
    for _ in 0..WIDTH.min(size) {
        // Once through the operator: what it does not make is not wanted.
        let w = operate(&random())?;
        basis.add(w);
    }
    let limit = (12 * wanted + 60).min(size);
    let mut columns: Vec<Vec<c64>> = Vec::new();
    let mut found = Vec::new();
    while columns.len() < basis.vectors.len() {
        if stopped() {
            return Err(WaveError::Stopped);
        }
        let w = operate(&basis.vectors[columns.len()])?;
        columns.push(basis.add(w));
        let n = columns.len();
        let whole = n == basis.vectors.len();
        if n >= limit || whole || (n >= 2 * wanted + 8 && n % 6 == 0) {
            found = pairs(&columns, &basis.vectors, wanted)?;
            if found.len() >= wanted || n >= limit || whole {
                break;
            }
        }
    }
    Ok(found)
}

/// The converged pairs among the `wanted` largest.
fn pairs(
    columns: &[Vec<c64>],
    vectors: &[Vec<c64>],
    wanted: usize,
) -> Result<Vec<(c64, Vec<c64>)>, WaveError> {
    let n = columns.len();
    let entry = |i: usize, j: usize| columns[j].get(i).copied().unwrap_or(NOTHING);
    let h = Mat::<c64>::from_fn(n, n, entry);
    let failed = |_| WaveError::Solve("the modes of a port were not found".into());
    let eigen = h.eigen().map_err(failed)?;
    let mut order: Vec<usize> = (0..n).collect();
    let value = |e: usize| eigen.S()[e];
    order.sort_by(|a, b| value(*b).norm().total_cmp(&value(*a).norm()));
    let mut out = Vec::new();
    for e in order.into_iter().take(wanted) {
        let y: Vec<c64> = (0..n).map(|i| eigen.U()[(i, e)]).collect();
        let size = inner(&y, &y).re.sqrt();
        let rest: f64 = (n..vectors.len())
            .map(|i| {
                let part: c64 = (0..n).map(|j| entry(i, j) * y[j]).sum();
                part.norm_sqr()
            })
            .sum();
        if !(size > 0.0) || !(rest.sqrt() <= CONVERGED * size * value(e).norm()) {
            continue;
        }
        let mut x = vec![NOTHING; vectors[0].len()];
        for (v, c) in vectors.iter().zip(&y) {
            x.iter_mut().zip(v).for_each(|(x, v)| *x += *c / size * *v);
        }
        out.push((value(e), x));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A diagonal operator turned by a shear, with one eigenvalue twice.
    #[test]
    fn equal_eigenvalues_are_both_found() {
        let n = 60;
        let own = |i: usize| match i {
            0 | 1 => c64::new(3.0, -0.5),
            2 => c64::new(-2.0, 0.0),
            _ => ONE / (i as f64),
        };
        let operate = |x: &[c64]| -> Result<Vec<c64>, WaveError> {
            Ok((0..n)
                .map(|i| own(i) * x[i] + if i + 5 < n { x[i + 5] * 0.1 } else { NOTHING })
                .collect())
        };
        let found = largest(n, 3, &operate, &|| false).unwrap();
        assert_eq!(found.len(), 3);
        for (v, wanted) in found.iter().zip([own(0), own(1), own(2)]) {
            assert!((v.0 - wanted).norm() < 1e-8, "{} {wanted}", v.0);
            let y = operate(&v.1).unwrap();
            let off: f64 = (y.iter().zip(&v.1))
                .map(|(y, x)| (*y - v.0 * *x).norm_sqr())
                .sum();
            assert!(off.sqrt() < 1e-7);
        }
    }
}
