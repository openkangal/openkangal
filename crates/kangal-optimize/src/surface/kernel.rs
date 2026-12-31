// SPDX-License-Identifier: AGPL-3.0-or-later
//! How alike values and slopes at two places are: the Matérn kernel (ν = 5/2)
//! and its derivatives (Rasmussen and Williams 2006, chapter 9.4), and what
//! is solved with the matrix of them.

use crate::place::gap;

/// What is known where: a value at every point, and at some of them the
/// slopes along the variables that have some.
#[derive(Clone, Debug)]
pub(super) struct Sites {
    pub points: Vec<Vec<f64>>,
    /// The points with slopes.
    pub sloped: Vec<usize>,
    /// The variables slopes go along: those between two ends, for one of
    /// choices has none.
    pub along: Vec<usize>,
}

/// The largest slope of the kernel is this times the rate.
const BEND: f64 = 5.0 / 3.0;

/// `sqrt(5)` times the distance in lengths.
fn far(rates: &[f64], a: &[f64], b: &[f64]) -> f64 {
    let both = rates.iter().zip(a.iter().zip(b));
    let r2: f64 = both.map(|(l, (a, b))| l * gap(*a, *b).powi(2)).sum();
    (5.0 * r2).sqrt()
}

fn values(r: f64) -> f64 {
    (1.0 + r + r * r / 3.0) * (-r).exp()
}

/// A value at `a` with the slope along `j` at `b`.
fn value_slope(rates: &[f64], a: &[f64], b: &[f64], r: f64, j: usize) -> f64 {
    BEND * rates[j] * (a[j] - b[j]) * (1.0 + r) * (-r).exp()
}

/// The slope along `i` at `a` with that along `j` at `b`.
fn slopes(rates: &[f64], a: &[f64], b: &[f64], r: f64, [i, j]: [usize; 2]) -> f64 {
    let own = if i == j { rates[i] * (1.0 + r) } else { 0.0 };
    let across = 5.0 * rates[i] * rates[j] * (a[i] - b[i]) * (a[j] - b[j]);
    BEND * (own - across) * (-r).exp()
}

impl Sites {
    /// The numbers known in all: the values, then the slopes, point by point.
    pub fn size(&self) -> usize {
        self.points.len() + self.sloped.len() * self.along.len()
    }

    /// The kernel of a value at `p` with all that is known.
    pub fn beside(&self, rates: &[f64], p: &[f64]) -> Vec<f64> {
        let of_value = self.points.iter().map(|q| values(far(rates, p, q)));
        let mut out: Vec<f64> = of_value.collect();
        for s in &self.sloped {
            let q = &self.points[*s];
            let r = far(rates, p, q);
            let along = self.along.iter();
            out.extend(along.map(|j| value_slope(rates, p, q, r, *j)));
        }
        out
    }

    /// The lower half of the matrix of the kernel, by rows. `nugget` is added
    /// to the diagonal for the sake of rounding; `doubt` is how far the
    /// slopes may be off, as a part of how much slopes vary.
    fn matrix(&self, rates: &[f64], nugget: f64, doubt: f64) -> Vec<f64> {
        let (n, dims) = (self.points.len(), self.along.len());
        let size = self.size();
        let mut out = vec![0.0; size * size];
        for r in 0..n {
            for c in 0..=r {
                out[r * size + c] = values(far(rates, &self.points[r], &self.points[c]));
            }
            out[r * size + r] += nugget;
        }
        for (k, a) in self.sloped.iter().enumerate() {
            let at = &self.points[*a];
            let from = n + k * dims;
            for (c, q) in self.points.iter().enumerate() {
                let r = far(rates, q, at);
                for (i, d) in self.along.iter().enumerate() {
                    out[(from + i) * size + c] = value_slope(rates, q, at, r, *d);
                }
            }
            for (m, b) in self.sloped[..=k].iter().enumerate() {
                let q = &self.points[*b];
                let r = far(rates, at, q);
                for (i, d) in self.along.iter().enumerate() {
                    for (j, e) in self.along.iter().enumerate() {
                        let v = slopes(rates, at, q, r, [*d, *e]);
                        out[(from + i) * size + n + m * dims + j] = v;
                    }
                }
            }
            for (i, d) in self.along.iter().enumerate() {
                out[(from + i) * size + from + i] += doubt * BEND * rates[*d];
            }
        }
        out
    }

    /// The lower factor of that matrix, by rows; none: it has none.
    pub fn factor(&self, rates: &[f64], nugget: f64, doubt: f64) -> Option<Vec<f64>> {
        let mut l = self.matrix(rates, nugget, doubt);
        let n = self.size();
        for r in 0..n {
            for c in 0..=r {
                let mut v = l[r * n + c];
                for k in 0..c {
                    v -= l[r * n + k] * l[c * n + k];
                }
                if r == c {
                    if !(v > 0.0) {
                        return None;
                    }
                    l[r * n + r] = v.sqrt();
                } else {
                    l[r * n + c] = v / l[c * n + c];
                }
            }
            l[r * n + r + 1..(r + 1) * n].fill(0.0);
        }
        Some(l)
    }
}

pub(super) fn forward(l: &[f64], b: &mut [f64]) {
    let n = b.len();
    for r in 0..n {
        let known: f64 = (0..r).map(|c| l[r * n + c] * b[c]).sum();
        b[r] = (b[r] - known) / l[r * n + r];
    }
}

pub(super) fn backward(l: &[f64], b: &mut [f64]) {
    let n = b.len();
    for r in (0..n).rev() {
        let known: f64 = (r + 1..n).map(|c| l[c * n + r] * b[c]).sum();
        b[r] = (b[r] - known) / l[r * n + r];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kernels of slopes are the differences of those of values.
    #[test]
    fn the_kernels_of_slopes_are_derivatives() {
        let rates = [3.0, 0.7];
        let (a, b) = ([0.2, 0.9], [0.55, 0.4]);
        let h = 1e-5;
        let moved = |p: [f64; 2], i: usize, h: f64| {
            let mut p = p;
            p[i] += h;
            p
        };
        for j in 0..2 {
            let of = |h| values(far(&rates, &a, &moved(b, j, h)));
            let seen = (of(h) - of(-h)) / (2.0 * h);
            let told = value_slope(&rates, &a, &b, far(&rates, &a, &b), j);
            assert!((told - seen).abs() < 1e-8, "{told} for {seen}");
            for i in 0..2 {
                let of = |h| {
                    let a = moved(a, i, h);
                    value_slope(&rates, &a, &b, far(&rates, &a, &b), j)
                };
                let seen = (of(h) - of(-h)) / (2.0 * h);
                let told = slopes(&rates, &a, &b, far(&rates, &a, &b), [i, j]);
                assert!((told - seen).abs() < 1e-8, "{told} for {seen}");
            }
        }
    }
}
