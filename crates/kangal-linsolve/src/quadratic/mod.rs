// SPDX-License-Identifier: AGPL-3.0-or-later
//! Equations of motion with damping: `Q(l) x = (l² M + l C + K) x`, for `l`
//! any complex number. None of the matrices needs to be symmetric, and the
//! stiffness may lose energy too (a complex factor for each of its parts).
//!
//! * [`Quadratic`]: the matrices; [`Equations`]: the same with the factors of
//!   the parts of the stiffness.
//! * `shifted.rs`: solutions of `Q(s) x = b` with one factor.
//! * `motions.rs`: the motions that die out or grow, `Q(l) x = 0`.
//! * `small.rs`: the answer to swings of very many frequencies.
//!
//! Design: `docs/design/simulation-core.md`, "Motions with damping".

mod motions;
mod shifted;
mod small;
#[cfg(test)]
mod tests;

pub use motions::{motions, motions_between, sum_of_motions, told, DampedMotion};
pub use shifted::Shifted;
pub use small::Small;

use crate::cholesky::Analysis;
use crate::rounding::length;
use crate::{Csr, SolveError};
use faer::c64;

/// Numbers further than this from their mirror image, beside the largest one,
/// are not symmetric.
const EVEN: f64 = 1e-12;

/// A damper: `size` times the outer product of `along` with itself. It ties
/// all freedoms it pulls at to each other, so it stands beside the sparse
/// matrix.
#[derive(Clone, Debug)]
pub struct Pull {
    pub size: f64,
    /// One number for each unknown.
    pub along: Vec<f64>,
}

/// Mass, damping and the parts of the stiffness, on one structure.
pub struct Quadratic {
    pattern: Csr,
    analysis: Analysis,
    mass: Vec<f64>,
    damping: Vec<f64>,
    parts: Vec<Vec<f64>>,
    pulls: Vec<Pull>,
    symmetric: bool,
}

/// `a` with the entries of its mirror image, which are zero where they are
/// not its own.
fn mirrored(a: &Csr) -> Csr {
    let mut out = crate::Coo::new(a.ncols, a.nrows);
    for r in 0..a.nrows {
        for k in a.indptr[r]..a.indptr[r + 1] {
            out.push(a.indices[k] as usize, r, 0.0);
        }
    }
    a.sum(&out.to_csr())
}

/// The numbers of `a` on the structure `on`, which holds its own.
fn laid(a: &Csr, on: &Csr) -> Vec<f64> {
    let mut out = vec![0.0; on.nnz()];
    for r in 0..a.nrows {
        for k in a.indptr[r]..a.indptr[r + 1] {
            if let Some(at) = on.position(r, a.indices[k] as usize) {
                out[at] += a.vals[k];
            }
        }
    }
    out
}

fn is_even(values: &[f64], on: &Csr) -> bool {
    let largest = values.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
    (0..on.nrows).all(|r| {
        (on.indptr[r]..on.indptr[r + 1]).all(|k| {
            let other = on.position(on.indices[k] as usize, r);
            let other = other.map_or(0.0, |at| values[at]);
            (values[k] - other).abs() <= EVEN * largest
        })
    })
}

impl Quadratic {
    /// `parts` add up to the stiffness; there is at least one. The structure
    /// of the factor is found here, its numbers later.
    pub fn new(
        mass: &Csr,
        damping: Option<&Csr>,
        parts: &[&Csr],
        pulls: Vec<Pull>,
    ) -> Result<Quadratic, SolveError> {
        let n = mass.nrows;
        let fits = |a: &Csr| a.nrows == n && a.ncols == n;
        let all = || {
            std::iter::once(mass)
                .chain(damping)
                .chain(parts.iter().copied())
        };
        let pulled = pulls
            .iter()
            .all(|p| p.along.len() == n && p.size.is_finite());
        if parts.is_empty() || !all().all(fits) || !pulled {
            return Err(SolveError::Shape);
        }
        let mut pattern = mass.clone();
        for more in all().skip(1) {
            pattern = pattern.sum(more);
        }
        let pattern = mirrored(&pattern);
        let on = |a: &Csr| laid(a, &pattern);
        let (mass, damping) = (on(mass), damping.map_or(vec![0.0; pattern.nnz()], on));
        let parts: Vec<Vec<f64>> = parts.iter().map(|a| on(a)).collect();
        let symmetric = (parts.iter().chain([&mass, &damping])).all(|v| is_even(v, &pattern));
        Ok(Quadratic {
            analysis: Analysis::of(&pattern)?,
            pattern,
            mass,
            damping,
            parts,
            pulls,
            symmetric,
        })
    }

    /// The number of unknowns.
    pub fn size(&self) -> usize {
        self.pattern.nrows
    }

    /// The memory of one factor of `Q(s)`.
    pub fn bytes(&self) -> usize {
        let sides = if self.symmetric { 2 } else { 4 };
        self.analysis.bytes().saturating_mul(sides)
    }

    /// With each part of the stiffness times its factor, such as `1 + i g` for
    /// a material with the loss factor `g`.
    pub fn with(&self, factors: &[c64]) -> Result<Equations<'_>, SolveError> {
        if factors.len() != self.parts.len() {
            return Err(SolveError::Shape);
        }
        let mut stiffness = vec![c64::default(); self.pattern.nnz()];
        for (part, by) in self.parts.iter().zip(factors) {
            for (k, v) in stiffness.iter_mut().zip(part) {
                *k += *by * *v;
            }
        }
        let mut out = Equations {
            of: self,
            stiffness,
            sizes: [0.0; 3],
        };
        out.sizes = out.measured();
        Ok(out)
    }

    /// `A x` for real numbers `values` on the structure, or `Aᵀ x`.
    fn apply(&self, values: &[f64], x: &[f64], across: bool) -> Vec<f64> {
        let mut y = vec![0.0; x.len()];
        let a = &self.pattern;
        for r in 0..a.nrows {
            for k in a.indptr[r]..a.indptr[r + 1] {
                let c = a.indices[k] as usize;
                if across {
                    y[c] += values[k] * x[r];
                } else {
                    y[r] += values[k] * x[c];
                }
            }
        }
        y
    }
}

/// [`Quadratic`] with a stiffness of its own.
pub struct Equations<'a> {
    of: &'a Quadratic,
    stiffness: Vec<c64>,
    /// The largest sums over a column of mass, damping and stiffness.
    sizes: [f64; 3],
}

impl Equations<'_> {
    pub fn size(&self) -> usize {
        self.of.size()
    }

    /// Are all numbers real, so that motions come in pairs?
    pub fn is_real(&self) -> bool {
        self.stiffness.iter().all(|k| k.im == 0.0)
    }

    pub fn is_symmetric(&self) -> bool {
        self.of.symmetric
    }

    fn measured(&self) -> [f64; 3] {
        let q = self.of;
        let mut sums = vec![[0.0; 3]; q.size()];
        for (k, c) in q.pattern.indices.iter().enumerate() {
            let own = &mut sums[*c as usize];
            own[0] += q.mass[k].abs();
            own[1] += q.damping[k].abs();
            own[2] += self.stiffness[k].norm();
        }
        for p in &q.pulls {
            let whole: f64 = p.along.iter().map(|d| d.abs()).sum();
            for (own, d) in sums.iter_mut().zip(&p.along) {
                own[1] += (p.size * whole * d).abs();
            }
        }
        [0, 1, 2].map(|i| sums.iter().map(|s| s[i]).fold(0.0, f64::max))
    }

    /// `(m M + c C + k K) x`; with `across` that of the conjugate transpose of
    /// each matrix.
    fn times(&self, [m, c, k]: [c64; 3], x: &[c64], across: bool) -> Vec<c64> {
        let (q, a) = (self.of, &self.of.pattern);
        let mut y = vec![c64::default(); x.len()];
        for r in 0..a.nrows {
            for at in a.indptr[r]..a.indptr[r + 1] {
                let column = a.indices[at] as usize;
                let stiff = match across {
                    false => self.stiffness[at],
                    true => self.stiffness[at].conj(),
                };
                let v = m * q.mass[at] + c * q.damping[at] + k * stiff;
                if across {
                    y[column] += v * x[r];
                } else {
                    y[r] += v * x[column];
                }
            }
        }
        if c != c64::default() {
            for p in &q.pulls {
                let by = c * p.size * against(&p.along, x);
                y.iter_mut().zip(&p.along).for_each(|(y, d)| *y += by * *d);
            }
        }
        y
    }

    /// `Q(l) x`, or `Q(l)ᴴ x` when `across`.
    fn value(&self, l: c64, x: &[c64], across: bool) -> Vec<c64> {
        let l = if across { l.conj() } else { l };
        self.times([l * l, l, c64::new(1.0, 0.0)], x, across)
    }

    /// How far `x` is from a motion with `l`: what is left of the equation
    /// over the size of its terms.
    pub fn remainder(&self, l: c64, x: &[c64]) -> f64 {
        length(&self.value(l, x, false)) / (self.whole(l) * length(x))
    }

    /// `|l|² |M| + |l| |C| + |K|`.
    fn whole(&self, l: c64) -> f64 {
        let ([m, c, k], l) = (self.sizes, l.norm());
        l * l * m + l * c + k
    }
}

/// The product of real and complex numbers.
fn against(a: &[f64], x: &[c64]) -> c64 {
    let each = a.iter().zip(x).filter(|(a, _)| **a != 0.0);
    each.fold(c64::default(), |s, (a, x)| s + *x * *a)
}

/// `aᴴ b`.
fn product(a: &[c64], b: &[c64]) -> c64 {
    a.iter()
        .zip(b)
        .fold(c64::default(), |s, (a, b)| s + a.conj() * *b)
}
