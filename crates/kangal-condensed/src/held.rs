// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part with some of its kept numbers held.
//!
//! A held number is a sum of unknowns, so nothing can be struck out. Springs
//! along the held rows `C` make `A = K + C' a C` solvable, and what they do is
//! taken out again exactly: with `Q = A⁻¹ C'` and `S = C Q` the answer to the
//! force `f` with the rows at 0 is `A⁻¹ f - Q S⁻¹ C A⁻¹ f`, whatever `a` is.

use crate::part::{add, dot, mixed, times};
use crate::{CondenseError, Part};
use kangal_linsolve::{Analysis, Cholesky, Coo, Csr, DenseCholesky, Pencil, SolveError};

pub(crate) struct Held<'a> {
    pub part: &'a Part,
    factor: Cholesky,
    /// The rows that are held.
    rows: Csr,
    /// `Q`, one column for each of them.
    lines: Vec<Vec<f64>>,
    small: DenseCholesky,
    stopped: &'a dyn Fn() -> bool,
}

/// The rows `which` of `a`.
fn chosen(a: &Csr, which: &[usize]) -> Csr {
    let mut out = Csr {
        nrows: which.len(),
        ncols: a.ncols,
        indptr: vec![0],
        indices: Vec::new(),
        vals: Vec::new(),
    };
    for &r in which {
        let range = a.indptr[r]..a.indptr[r + 1];
        out.indices.extend(&a.indices[range.clone()]);
        out.vals.extend(&a.vals[range]);
        out.indptr.push(out.indices.len());
    }
    out
}

/// `K + C' a C`, each spring about as stiff as the part is there.
fn sprung(k: &Csr, rows: &Csr) -> Csr {
    let own = k.diagonal();
    let mut more = Coo::new(k.nrows, k.ncols);
    for r in 0..rows.nrows {
        let range = rows.indptr[r]..rows.indptr[r + 1];
        let soft = |p: usize| rows.vals[p].powi(2) / own[rows.indices[p] as usize];
        let give: f64 = range.clone().map(soft).sum();
        let stiff = if give > 0.0 && give.is_finite() {
            1.0 / give
        } else {
            1.0
        };
        for p in range.clone() {
            for q in range.clone() {
                let v = stiff * rows.vals[p] * rows.vals[q];
                more.push(rows.indices[p] as usize, rows.indices[q] as usize, v);
            }
        }
    }
    k.sum(&more.to_csr())
}

impl<'a> Held<'a> {
    /// `part` with the kept numbers `which` held; the factor may take
    /// `memory` bytes.
    pub fn new(
        part: &'a Part,
        which: &[usize],
        memory: usize,
        stopped: &'a dyn Fn() -> bool,
    ) -> Result<Held<'a>, CondenseError> {
        let rows = chosen(&part.kept, which);
        let matrix = sprung(&part.stiffness, &rows);
        let analysis = Analysis::of(&matrix)?;
        if analysis.bytes() > memory {
            return Err(CondenseError::TooLarge(analysis.bytes()));
        }
        let loose = |e: SolveError| match e {
            SolveError::NotPositiveDefinite => CondenseError::Loose,
            other => other.into(),
        };
        let factor = analysis.factor(&matrix, stopped).map_err(loose)?;
        let pushes: Vec<Vec<f64>> = which.iter().map(|r| part.push(*r)).collect();
        let lines = factor.solve_all(&pushes)?;
        let count = which.len();
        let mut small = vec![0.0; count * count];
        for (j, line) in lines.iter().enumerate() {
            small[j * count..(j + 1) * count].copy_from_slice(&times(&rows, line));
        }
        let small = DenseCholesky::factor(small, count, stopped).map_err(|e| match e {
            SolveError::NotPositiveDefinite => CondenseError::Tied,
            other => other.into(),
        })?;
        Ok(Held {
            part,
            factor,
            rows,
            lines,
            small,
            stopped,
        })
    }

    /// The answers to `forces` with the rows at 0.
    pub fn solve_all(&self, forces: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        if (self.stopped)() {
            return Err(SolveError::Stopped);
        }
        let mut out = self.factor.solve_all(forces)?;
        for x in &mut out {
            let mut by = times(&self.rows, x);
            self.small.solve(&mut by);
            for (line, by) in self.lines.iter().zip(&by) {
                add(x, -by, line);
            }
        }
        Ok(out)
    }

    /// How the part follows when one held number is 1 and the others 0: one
    /// column for each.
    pub fn follows(&self) -> Vec<Vec<f64>> {
        let count = self.lines.len();
        let of = |j: usize| {
            let mut by = vec![0.0; count];
            by[j] = 1.0;
            self.small.solve(&mut by);
            mixed(&self.lines, &by, self.part.size())
        };
        (0..count).map(of).collect()
    }
}

impl Pencil for Held<'_> {
    fn size(&self) -> usize {
        self.part.size()
    }

    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        Ok(self.solve_all(&[b.to_vec()])?.swap_remove(0))
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        Held::solve_all(self, b)
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        self.part.mass.matvec(x, y);
    }
}

/// `vectors` as columns of length 1 in the mass of `part`, each without what
/// the ones before it and `known` have; one that is nothing then is left out.
pub(crate) fn beside(part: &Part, known: &[Vec<f64>], vectors: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    /// What is left of a vector that is made of the others.
    const NOTHING: f64 = 1e-8;
    let mut own: Vec<Vec<f64>> = Vec::with_capacity(vectors.len());
    for mut v in vectors {
        let before = dot(&v, &times(&part.mass, &v)).sqrt();
        // Twice, so that rounding leaves nothing of them.
        for _ in 0..2 {
            for other in known.iter().chain(&own) {
                let by = dot(other, &times(&part.mass, &v));
                add(&mut v, -by, other);
            }
        }
        let left = dot(&v, &times(&part.mass, &v)).sqrt();
        if left > NOTHING * before {
            v.iter_mut().for_each(|x| *x /= left);
            own.push(v);
        }
    }
    own
}
