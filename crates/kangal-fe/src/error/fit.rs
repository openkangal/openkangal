// SPDX-License-Identifier: AGPL-3.0-or-later
//! Least-squares polynomials in space around a point.
//!
//! Design: `docs/design/error-estimate.md`.

use super::{dot, sub, MAX_COMPONENTS};

/// Terms of the full polynomial of degree 0, 1 and 2 in three variables.
const TERMS: [usize; 3] = [1, 4, 10];
const MOST: usize = 10;

/// A pivot this small against its diagonal means the points do not
/// determine the polynomial (all in a plane, for example).
const FLAT: f64 = 1e-9;

/// Samples at the rim of a patch weigh `1 / (1 + FADE)` of those at the
/// origin.
const FADE: f64 = 4.0;

/// A polynomial with one column of coefficients per component.
pub(super) struct Fit {
    origin: [f64; 3],
    scale: f64,
    terms: usize,
    coefficients: [[f64; MAX_COMPONENTS]; MOST],
    /// How much of a random error of the samples is left at the origin (as a
    /// variance): one for a single sample, more when the fit has to reach
    /// out of its samples.
    pub gain: f64,
}

fn basis(x: [f64; 3]) -> [f64; MOST] {
    let [x, y, z] = x;
    [1.0, x, y, z, x * x, y * y, z * z, y * z, x * z, x * y]
}

impl Fit {
    /// Fit a polynomial of `degree` to samples `(position, values)`, the
    /// origin being the place it is wanted at. `None` when the samples do
    /// not determine it.
    pub fn new<'a>(
        origin: [f64; 3],
        degree: usize,
        samples: impl Iterator<Item = ([f64; 3], &'a [f64])> + Clone,
    ) -> Option<Fit> {
        let terms = TERMS[degree];
        let scale = samples
            .clone()
            .map(|(p, _)| super::distance(p, origin))
            .fold(0.0, f64::max);
        if scale <= 0.0 {
            return None;
        }
        let mut a = [[0.0; MOST]; MOST];
        let mut rhs = [[0.0; MAX_COMPONENTS]; MOST];
        let mut count = 0;
        for (p, v) in samples {
            let x = sub(p, origin).map(|x| x / scale);
            let f = basis(x);
            let weight = 1.0 / (1.0 + FADE * dot(x, x));
            for i in 0..terms {
                for j in 0..=i {
                    a[i][j] += weight * f[i] * f[j];
                }
                for (r, v) in rhs[i].iter_mut().zip(v) {
                    *r += weight * f[i] * v;
                }
            }
            count += 1;
        }
        if count < terms {
            return None;
        }
        factor(&mut a, terms)?;
        let mut first = [[0.0; 1]; MOST];
        first[0][0] = 1.0;
        solve(&a, terms, &mut first);
        solve(&a, terms, &mut rhs);
        Some(Fit {
            origin,
            scale,
            terms,
            coefficients: rhs,
            gain: first[0][0],
        })
    }

    /// The value at `p`.
    pub fn at(&self, p: [f64; 3]) -> [f64; MAX_COMPONENTS] {
        let f = basis(sub(p, self.origin).map(|x| x / self.scale));
        let mut out = [0.0; MAX_COMPONENTS];
        for (f, row) in f.iter().zip(&self.coefficients).take(self.terms) {
            for (o, c) in out.iter_mut().zip(row) {
                *o += f * c;
            }
        }
        out
    }
}

/// Cholesky factor in the lower triangle.
fn factor(a: &mut [[f64; MOST]; MOST], n: usize) -> Option<()> {
    for i in 0..n {
        let diagonal = a[i][i];
        for j in 0..=i {
            let s: f64 = (0..j).map(|k| a[i][k] * a[j][k]).sum();
            if i == j {
                let pivot = diagonal - s;
                if pivot <= FLAT * diagonal || !pivot.is_finite() {
                    return None;
                }
                a[i][i] = pivot.sqrt();
            } else {
                a[i][j] = (a[i][j] - s) / a[j][j];
            }
        }
    }
    Some(())
}

/// Solve with the factor, all columns of `x` at once.
fn solve<const C: usize>(l: &[[f64; MOST]; MOST], n: usize, x: &mut [[f64; C]; MOST]) {
    for i in 0..n {
        for c in 0..C {
            let s: f64 = (0..i).map(|k| l[i][k] * x[k][c]).sum();
            x[i][c] = (x[i][c] - s) / l[i][i];
        }
    }
    for i in (0..n).rev() {
        for c in 0..C {
            let s: f64 = (i + 1..n).map(|k| l[k][i] * x[k][c]).sum();
            x[i][c] = (x[i][c] - s) / l[i][i];
        }
    }
}
