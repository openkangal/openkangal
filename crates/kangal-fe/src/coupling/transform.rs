// SPDX-License-Identifier: AGPL-3.0-or-later
//! `u = T q + g`: the resolved equations applied to assembled matrices and
//! vectors. `Tᵀ K T` keeps a symmetric positive definite matrix symmetric
//! and positive definite; it serves stiffness, mass, geometric stiffness
//! or conduction alike. Design: `docs/design/mesh-connections.md`.

use super::equations::{Note, NONE, ROUNDING};
use kangal_linsolve::Csr;
use std::collections::BTreeMap;

/// One resolved equation: `u[pivot] = Σ t u + value`, where `u` are
/// freedoms that were still independent when the row was found. The
/// original equation is `divisor · row + Σ factor · earlier row`.
#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub pivot: usize,
    pub terms: Vec<(usize, f64)>,
    pub value: f64,
    pub equation: usize,
    pub divisor: f64,
    pub steps: Vec<(usize, f64)>,
}

/// The dependent freedoms expressed by the independent ones.
#[derive(Clone, Debug)]
pub struct Transform {
    /// The freedoms that stay unknown, ascending.
    pub free: Vec<usize>,
    /// What was met on the way: redundant equations and the like.
    pub notes: Vec<Note>,
    rows: Vec<Row>,
    equations: usize,
    t: Csr,
    g: Vec<f64>,
}

/// Constraint forces split over the equations.
#[derive(Clone, Debug)]
pub struct Multipliers {
    /// One per equation of the set; `K u - f = Cᵀ λ`.
    pub values: Vec<f64>,
    /// Largest force left at an independent freedom: zero in balance.
    pub unbalanced: f64,
}

impl Transform {
    pub(crate) fn new(
        n: usize,
        rows: Vec<Row>,
        row_of: &[u32],
        equations: usize,
        notes: Vec<Note>,
    ) -> Self {
        let free: Vec<usize> = (0..n).filter(|&i| row_of[i] == NONE).collect();
        let mut index = vec![NONE; n];
        for (q, &i) in free.iter().enumerate() {
            index[i] = q as u32;
        }
        // Rows hold only freedoms that became dependent later, so going
        // backwards every one met is already expressed by free ones.
        let mut full: Vec<Vec<(u32, f64)>> = vec![Vec::new(); rows.len()];
        let mut g = vec![0.0; n];
        for (k, row) in rows.iter().enumerate().rev() {
            let mut sum: BTreeMap<u32, f64> = BTreeMap::new();
            let mut value = row.value;
            for &(i, t) in &row.terms {
                if row_of[i] == NONE {
                    *sum.entry(index[i]).or_insert(0.0) += t;
                } else {
                    for &(q, c) in &full[row_of[i] as usize] {
                        *sum.entry(q).or_insert(0.0) += t * c;
                    }
                    value += t * g[i];
                }
            }
            let floor = ROUNDING * sum.values().fold(0.0f64, |m, c| m.max(c.abs()));
            full[k] = sum.into_iter().filter(|c| c.1.abs() > floor).collect();
            g[row.pivot] = value;
        }
        let mut t = Csr {
            nrows: n,
            ncols: free.len(),
            indptr: vec![0],
            indices: Vec::new(),
            vals: Vec::new(),
        };
        for i in 0..n {
            if row_of[i] == NONE {
                t.indices.push(index[i]);
                t.vals.push(1.0);
            } else {
                for &(q, c) in &full[row_of[i] as usize] {
                    t.indices.push(q);
                    t.vals.push(c);
                }
            }
            t.indptr.push(t.indices.len());
        }
        Transform {
            free,
            notes,
            rows,
            equations,
            t,
            g,
        }
    }

    /// `T`, one row per freedom, one column per unknown.
    pub fn matrix(&self) -> &Csr {
        &self.t
    }

    /// `g`, the part of the freedoms that does not depend on the unknowns.
    pub fn constants(&self) -> &[f64] {
        &self.g
    }

    /// `Tᵀ K T` of a symmetric matrix; the result is exactly symmetric.
    pub fn reduce_matrix(&self, k: &Csr) -> Csr {
        let kt = product(k, &self.t, false);
        let lower = product(&transposed(&self.t), &kt, true);
        mirrored(&lower)
    }

    /// `Tᵀ (f - K g)`.
    pub fn reduce_vector(&self, k: &Csr, f: &[f64]) -> Vec<f64> {
        let mut rest = f.to_vec();
        if self.g.iter().any(|&x| x != 0.0) {
            let mut kg = vec![0.0; f.len()];
            k.matvec(&self.g, &mut kg);
            for (r, x) in rest.iter_mut().zip(kg) {
                *r -= x;
            }
        }
        self.gather(&rest)
    }

    /// `Tᵀ v`: forces moved from dependent freedoms to the unknowns.
    pub fn gather(&self, v: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.t.ncols];
        for (r, x) in v.iter().enumerate() {
            if *x != 0.0 {
                for p in self.t.indptr[r]..self.t.indptr[r + 1] {
                    out[self.t.indices[p] as usize] += self.t.vals[p] * x;
                }
            }
        }
        out
    }

    /// All freedoms from the unknowns, `T q + g`.
    pub fn expand(&self, q: &[f64]) -> Vec<f64> {
        let mut u = self.expand_change(q);
        for (x, g) in u.iter_mut().zip(&self.g) {
            *x += g;
        }
        u
    }

    /// `T q` alone: a mode, or the change caused by a load.
    pub fn expand_change(&self, q: &[f64]) -> Vec<f64> {
        let mut u = vec![0.0; self.t.nrows];
        self.t.matvec(q, &mut u);
        u
    }

    /// Splits the forces `r = K u - f` the constraints put on the
    /// freedoms over the equations. Of equations that say the same, the
    /// first one gets the force.
    pub fn multipliers(&self, r: &[f64]) -> Multipliers {
        let mut rest = r.to_vec();
        let mut of_row = vec![0.0; self.rows.len()];
        for (m, row) in of_row.iter_mut().zip(&self.rows) {
            *m = rest[row.pivot];
            rest[row.pivot] = 0.0;
            for &(i, t) in &row.terms {
                rest[i] += *m * t;
            }
        }
        let mut values = vec![0.0; self.equations];
        for (k, row) in self.rows.iter().enumerate().rev() {
            let l = of_row[k] / row.divisor;
            values[row.equation] = l;
            for &(earlier, factor) in &row.steps {
                of_row[earlier] -= l * factor;
            }
        }
        Multipliers {
            values,
            unbalanced: kangal_field::largest(rest.iter().map(|x| x.abs())),
        }
    }
}

fn transposed(a: &Csr) -> Csr {
    let mut indptr = vec![0usize; a.ncols + 1];
    for &c in &a.indices {
        indptr[c as usize + 1] += 1;
    }
    for i in 0..a.ncols {
        indptr[i + 1] += indptr[i];
    }
    let mut at = indptr.clone();
    let mut indices = vec![0u32; a.nnz()];
    let mut vals = vec![0.0; a.nnz()];
    for r in 0..a.nrows {
        for p in a.indptr[r]..a.indptr[r + 1] {
            let slot = &mut at[a.indices[p] as usize];
            indices[*slot] = r as u32;
            vals[*slot] = a.vals[p];
            *slot += 1;
        }
    }
    Csr {
        nrows: a.ncols,
        ncols: a.nrows,
        indptr,
        indices,
        vals,
    }
}

/// `A B` row by row; with `lower` only the entries up to the diagonal.
fn product(a: &Csr, b: &Csr, lower: bool) -> Csr {
    let mut sum = vec![0.0; b.ncols];
    let mut seen = vec![NONE; b.ncols];
    let mut columns: Vec<u32> = Vec::new();
    let mut out = Csr {
        nrows: a.nrows,
        ncols: b.ncols,
        indptr: vec![0],
        indices: Vec::new(),
        vals: Vec::new(),
    };
    for r in 0..a.nrows {
        columns.clear();
        for p in a.indptr[r]..a.indptr[r + 1] {
            let (k, x) = (a.indices[p] as usize, a.vals[p]);
            for q in b.indptr[k]..b.indptr[k + 1] {
                let c = b.indices[q] as usize;
                if lower && c > r {
                    break;
                }
                if seen[c] != r as u32 {
                    seen[c] = r as u32;
                    sum[c] = 0.0;
                    columns.push(c as u32);
                }
                sum[c] += x * b.vals[q];
            }
        }
        columns.sort_unstable();
        for &c in &columns {
            out.indices.push(c);
            out.vals.push(sum[c as usize]);
        }
        out.indptr.push(out.indices.len());
    }
    out
}

/// The full symmetric matrix of its lower half.
fn mirrored(lower: &Csr) -> Csr {
    let upper = transposed(lower);
    let mut out = Csr {
        nrows: lower.nrows,
        ncols: lower.ncols,
        indptr: vec![0],
        indices: Vec::with_capacity(2 * lower.nnz()),
        vals: Vec::with_capacity(2 * lower.nnz()),
    };
    for r in 0..lower.nrows {
        for (half, diagonal) in [(lower, true), (&upper, false)] {
            for p in half.indptr[r]..half.indptr[r + 1] {
                if diagonal || half.indices[p] as usize != r {
                    out.indices.push(half.indices[p]);
                    out.vals.push(half.vals[p]);
                }
            }
        }
        out.indptr.push(out.indices.len());
    }
    out
}
