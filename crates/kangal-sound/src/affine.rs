// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solutions of `(sum c_t(w) A_t) p = sum g_i(w) f_i` at many frequencies
//! from full solutions at a few: the answer changes smoothly with the
//! frequency, so it is a combination of answers at others. Frequencies are
//! added where the equations are met worst until they are met everywhere.
//! Design: `docs/design/sound.md`, "Many frequencies".

use crate::SoundError;
use faer::linalg::solvers::Solve;
use faer::Mat;
use kangal_linsolve::{c64, Analysis, ComplexCsr, Csr, SolveError};

/// Real matrices of one structure and real right sides; which rows are held
/// at zero is already in them.
pub(crate) struct Affine {
    pub matrices: Vec<Csr>,
    pub forces: Vec<Vec<f64>>,
}

/// The factors of the matrices and of the right sides at one frequency.
#[derive(Clone, Debug)]
pub(crate) struct Factors {
    pub frequency: f64,
    pub matrices: Vec<c64>,
    pub forces: Vec<c64>,
}

/// The solutions at all frequencies.
pub struct Combined {
    basis: Vec<Vec<c64>>,
    /// For each matrix its products with the basis from both sides.
    small: Vec<Vec<Vec<c64>>>,
    /// At each frequency the parts of the basis.
    parts: Vec<Vec<c64>>,
    /// The largest remainder of the equations, as a part of the right side.
    pub remainder: f64,
}

/// The remainder of the equations left at every frequency.
const LEFT: f64 = 1e-5;
/// The remainder of a full solution.
const EXACT: f64 = 1e-8;
/// Random vectors by which a remainder is judged while frequencies are
/// added: their products with it have its length to about a fifth.
const SAMPLES: usize = 16;
/// A solution this much a combination of the others is not added.
const DEPENDENT: f64 = 1e-9;

pub(crate) fn solve(
    affine: &Affine,
    at: &[Factors],
    stopped: &dyn Fn() -> bool,
) -> Result<Combined, SoundError> {
    let first = affine.matrices.first().ok_or(SoundError::BadMesh)?;
    let analysis = Analysis::of(first)?;
    let mut run = Run::new(affine);
    let mut done = vec![false; at.len()];
    // Both ends first, then where the remainder is largest.
    let mut next = (!at.is_empty()).then_some(0);
    let mut parts = vec![Vec::new(); at.len()];
    let mut remainder = vec![f64::INFINITY; at.len()];
    let mut whole = false;
    while let Some(i) = next {
        if stopped() {
            return Err(SoundError::Stopped);
        }
        done[i] = true;
        let x = full(affine, &analysis, &at[i], stopped)?;
        run.add(x);
        if i == 0 && at.len() > 1 {
            next = Some(at.len() - 1);
            continue;
        }
        loop {
            for (k, f) in at.iter().enumerate() {
                parts[k] = run.parts(f)?;
                remainder[k] = if whole {
                    run.remainder(f, &parts[k])
                } else {
                    run.guess(f, &parts[k])
                };
            }
            let open = (0..at.len()).filter(|k| !done[*k] && !(remainder[*k] <= LEFT));
            next = open.max_by(|a, b| rank(remainder[*a]).total_cmp(&rank(remainder[*b])));
            // What the samples let pass is measured once more in full.
            if next.is_some() || whole {
                break;
            }
            whole = true;
        }
    }
    let measured = at.iter().zip(&parts).map(|(f, p)| run.remainder(f, p));
    Ok(Combined {
        remainder: measured.fold(0.0, kangal_field::larger),
        basis: run.basis,
        small: run.small,
        parts,
    })
}

/// What is no number comes first.
fn rank(v: f64) -> f64 {
    if v.is_nan() {
        f64::INFINITY
    } else {
        v
    }
}

/// The full solution at one frequency.
fn full(
    affine: &Affine,
    analysis: &Analysis,
    at: &Factors,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<c64>, SoundError> {
    let terms: Vec<(c64, &Csr)> = at.matrices.iter().copied().zip(&affine.matrices).collect();
    let a = ComplexCsr::sum(&terms)?;
    let factor = analysis.factor_complex(&a, stopped)?;
    let b = side(&affine.forces, &at.forces, a.pattern.nrows);
    factor.solve_checked(&a, &b, EXACT).map_err(|e| match e {
        SolveError::NoConvergence(_) => SoundError::AtResonance(at.frequency),
        e => e.into(),
    })
}

fn side(forces: &[Vec<f64>], factors: &[c64], size: usize) -> Vec<c64> {
    let mut b = vec![c64::default(); size];
    for (f, g) in forces.iter().zip(factors) {
        for (b, f) in b.iter_mut().zip(f) {
            *b += *g * *f;
        }
    }
    b
}

/// `y = A x` with a real matrix.
pub(crate) fn times(a: &Csr, x: &[c64]) -> Vec<c64> {
    let row = |r: usize| {
        let own = a.indptr[r]..a.indptr[r + 1];
        let mut sum = c64::default();
        for (v, c) in a.vals[own.clone()].iter().zip(&a.indices[own]) {
            sum += x[*c as usize] * *v;
        }
        sum
    };
    (0..a.nrows).map(row).collect()
}

/// `aᴴ b`.
fn inner(a: &[c64], b: &[c64]) -> c64 {
    let mut sum = c64::default();
    for (a, b) in a.iter().zip(b) {
        sum += a.conj() * *b;
    }
    sum
}

fn length(v: &[c64]) -> f64 {
    v.iter().map(|v| v.norm_sqr()).sum::<f64>().sqrt()
}

/// The basis so far and everything small that follows from it.
struct Run<'a> {
    affine: &'a Affine,
    basis: Vec<Vec<c64>>,
    small: Vec<Vec<Vec<c64>>>,
    /// The right sides on the basis: for each vector its product with each.
    forces: Vec<Vec<c64>>,
    /// For each matrix its products with the random vectors.
    samples: Vec<Vec<Vec<f64>>>,
    /// For each matrix and vector of the basis their products with those.
    sampled: Vec<Vec<Vec<c64>>>,
    /// For each right side its products with the random vectors.
    sampled_forces: Vec<Vec<f64>>,
    /// The products of the right sides with each other.
    gram: Vec<Vec<f64>>,
}

impl<'a> Run<'a> {
    fn new(affine: &'a Affine) -> Run<'a> {
        let size = affine.matrices[0].nrows;
        let random = signs(size);
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let of = |a: &Csr| -> Vec<Vec<f64>> {
            let each = random.iter().map(|s| {
                let mut y = vec![0.0; size];
                a.matvec(s, &mut y);
                y
            });
            each.collect()
        };
        let all = &affine.forces;
        Run {
            basis: Vec::new(),
            small: vec![Vec::new(); affine.matrices.len()],
            forces: Vec::new(),
            samples: affine.matrices.iter().map(of).collect(),
            sampled: vec![Vec::new(); affine.matrices.len()],
            sampled_forces: (all.iter())
                .map(|f| random.iter().map(|s| dot(s, f)).collect())
                .collect(),
            gram: (all.iter())
                .map(|a| all.iter().map(|b| dot(a, b)).collect())
                .collect(),
            affine,
        }
    }

    /// Takes a solution into the basis, unless it is in it already.
    fn add(&mut self, mut x: Vec<c64>) {
        let whole = length(&x);
        for _ in 0..3 {
            for v in &self.basis {
                let c = inner(v, &x);
                x.iter_mut().zip(v).for_each(|(x, v)| *x -= c * *v);
            }
        }
        let left = length(&x);
        if !(left > DEPENDENT * whole) {
            return;
        }
        x.iter_mut().for_each(|x| *x /= left);
        self.basis.push(x);
        let new = &self.basis[self.basis.len() - 1];
        for (t, a) in self.affine.matrices.iter().enumerate() {
            let y = times(a, new);
            let column: Vec<c64> = self.basis.iter().map(|v| inner(v, &y)).collect();
            // The matrices are real and symmetric, so the row is the
            // conjugate of the column.
            for (row, c) in self.small[t].iter_mut().zip(&column) {
                row.push(*c);
            }
            self.small[t].push(column.iter().map(|c| c.conj()).collect());
            let own = self.samples[t].iter().map(|s| {
                let mut sum = c64::default();
                s.iter().zip(new).for_each(|(s, x)| sum += *x * *s);
                sum
            });
            self.sampled[t].push(own.collect());
        }
        let on = |f: &Vec<f64>| {
            let mut sum = c64::default();
            f.iter().zip(new).for_each(|(f, x)| sum += x.conj() * *f);
            sum
        };
        self.forces
            .push(self.affine.forces.iter().map(on).collect());
    }

    /// The combination of the basis that meets the equations on the basis.
    fn parts(&self, at: &Factors) -> Result<Vec<c64>, SoundError> {
        let n = self.basis.len();
        let sum = |i: usize, j: usize| {
            let mut sum = c64::default();
            for (c, a) in at.matrices.iter().zip(&self.small) {
                sum += *c * a[i][j];
            }
            sum
        };
        let force = |i: usize| {
            let mut sum = c64::default();
            for (g, f) in at.forces.iter().zip(&self.forces[i]) {
                sum += *g * *f;
            }
            sum
        };
        let a = Mat::from_fn(n, n, sum);
        let b = Mat::from_fn(n, 1, |i, _| force(i));
        let x = a.partial_piv_lu().solve(&b);
        let out: Vec<c64> = (0..n).map(|i| x[(i, 0)]).collect();
        if out.iter().all(|x| x.is_finite()) {
            Ok(out)
        } else {
            Err(SoundError::AtResonance(at.frequency))
        }
    }

    /// The length of the right side.
    fn force(&self, at: &Factors) -> f64 {
        let mut sum = c64::default();
        for (a, row) in at.forces.iter().zip(&self.gram) {
            for (b, g) in at.forces.iter().zip(row) {
                sum += a.conj() * *b * *g;
            }
        }
        sum.re.max(0.0).sqrt()
    }

    /// The remainder of the equations as the random vectors see it, as a part
    /// of the right side.
    fn guess(&self, at: &Factors, parts: &[c64]) -> f64 {
        let mut left = vec![c64::default(); SAMPLES];
        for (g, f) in at.forces.iter().zip(&self.sampled_forces) {
            left.iter_mut().zip(f).for_each(|(l, f)| *l += *g * *f);
        }
        for (c, a) in at.matrices.iter().zip(&self.sampled) {
            for (part, a) in parts.iter().zip(a) {
                let by = *c * *part;
                left.iter_mut().zip(a).for_each(|(l, a)| *l -= by * *a);
            }
        }
        let size = length(&left) / (SAMPLES as f64).sqrt();
        relative(size, self.force(at))
    }

    fn remainder(&self, at: &Factors, parts: &[c64]) -> f64 {
        let size = self.affine.matrices[0].nrows;
        let x = combine(&self.basis, parts, size);
        let mut left = side(&self.affine.forces, &at.forces, size);
        for (c, a) in at.matrices.iter().zip(&self.affine.matrices) {
            for (l, y) in left.iter_mut().zip(times(a, &x)) {
                *l -= *c * y;
            }
        }
        relative(length(&left), self.force(at))
    }
}

fn relative(size: f64, whole: f64) -> f64 {
    if whole > 0.0 {
        size / whole
    } else {
        size
    }
}

fn combine(basis: &[Vec<c64>], parts: &[c64], size: usize) -> Vec<c64> {
    let mut out = vec![c64::default(); size];
    for (v, part) in basis.iter().zip(parts) {
        out.iter_mut().zip(v).for_each(|(o, v)| *o += *part * *v);
    }
    out
}

/// Vectors of random signs, the same in every run.
fn signs(size: usize) -> Vec<Vec<f64>> {
    let mut state = 1u64;
    let mut sign = || {
        // Xorshift (G. Marsaglia, J. Statistical Software 8 (2003) 14).
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        if state >> 63 == 0 {
            1.0
        } else {
            -1.0
        }
    };
    (0..SAMPLES)
        .map(|_| (0..size).map(|_| sign()).collect())
        .collect()
}

impl Combined {
    /// Full solutions that were needed.
    pub fn solutions(&self) -> usize {
        self.basis.len()
    }

    /// The solution at frequency number `i`.
    pub fn at(&self, i: usize) -> Vec<c64> {
        let size = self.basis.first().map_or(0, Vec::len);
        combine(&self.basis, &self.parts[i], size)
    }

    /// At every frequency the sum of `values` at nodes with their weights.
    pub fn read(&self, weights: &[(u32, f64)]) -> Vec<c64> {
        let of = |v: &Vec<c64>| {
            let mut sum = c64::default();
            weights.iter().for_each(|(n, w)| sum += v[*n as usize] * *w);
            sum
        };
        let each: Vec<c64> = self.basis.iter().map(of).collect();
        let at = |parts: &Vec<c64>| {
            let mut sum = c64::default();
            parts.iter().zip(&each).for_each(|(p, e)| sum += *p * *e);
            sum
        };
        self.parts.iter().map(at).collect()
    }

    /// At every frequency `pᴴ A p` with matrix number `t`.
    pub(crate) fn square(&self, t: usize) -> Vec<f64> {
        let at = |parts: &Vec<c64>| {
            let mut sum = c64::default();
            for (a, row) in parts.iter().zip(&self.small[t]) {
                for (b, m) in parts.iter().zip(row) {
                    sum += a.conj() * *m * *b;
                }
            }
            sum.re
        };
        self.parts.iter().map(at).collect()
    }
}

#[cfg(test)]
#[path = "affine_tests.rs"]
mod tests;
