// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of the unknowns left by supports and ties, `Tᵀ K T`, put
//! together element by element on a structure that is worked out once. Only
//! the lower half is kept. Design: `docs/design/nonlinear.md`, "Equations".

use kangal_linsolve::{Analysis, Cholesky, Csr, SolveError};

const NONE: u32 = u32::MAX;

/// Freedoms expressed by unknowns, and the structure of the equations.
pub(super) struct Equations {
    /// One row per freedom, one column per unknown.
    t: Csr,
    empty: Csr,
    analysis: Analysis,
}

/// A square of one vector on freedoms: `factor v vᵀ`.
pub(super) struct Square {
    pub terms: Vec<(u32, f64)>,
    pub factor: f64,
}

impl Equations {
    /// `groups`: freedoms that meet in one element, patch or spring.
    pub fn new(
        t: &Csr,
        groups: impl Iterator<Item = Vec<u32>>,
        memory: usize,
    ) -> Result<Equations, SolveError> {
        let (mut ptr, mut members) = (vec![0usize], Vec::new());
        let mut own: Vec<u32> = Vec::new();
        for group in groups {
            own.clear();
            for f in group {
                own.extend_from_slice(&t.indices[row(t, f)]);
            }
            own.sort_unstable();
            own.dedup();
            members.extend_from_slice(&own);
            ptr.push(members.len());
        }
        let empty = structure(t.ncols, &ptr, &members);
        let analysis = Analysis::of(&empty)?;
        if analysis.bytes() > memory {
            return Err(SolveError::TooLarge(analysis.bytes()));
        }
        Ok(Equations {
            t: t.clone(),
            empty,
            analysis,
        })
    }

    pub fn unknowns(&self) -> usize {
        self.t.ncols
    }

    /// About how many solutions take as long as making a factor.
    pub fn worth(&self) -> usize {
        self.analysis.worth()
    }

    pub fn zero(&self) -> Csr {
        self.empty.clone()
    }

    pub fn factor(&self, k: &Csr, stopped: &dyn Fn() -> bool) -> Result<Cholesky, SolveError> {
        // A pivot that is no number would pass as one.
        if k.vals.iter().any(|v| !v.is_finite()) {
            return Err(SolveError::NotPositiveDefinite);
        }
        self.analysis.factor(k, stopped)
    }

    /// Adds the full symmetric matrix `of` between `freedoms`.
    pub fn add(&self, k: &mut Csr, freedoms: &[u32], of: &[f64]) {
        let size = freedoms.len();
        for (i, &a) in freedoms.iter().enumerate() {
            for p in row(&self.t, a) {
                let (r, x) = (self.t.indices[p], self.t.vals[p]);
                for (j, &b) in freedoms.iter().enumerate() {
                    let v = of[i * size + j];
                    if v == 0.0 {
                        continue;
                    }
                    for q in row(&self.t, b) {
                        let c = self.t.indices[q];
                        if c <= r {
                            put(k, r, c, x * v * self.t.vals[q]);
                        }
                    }
                }
            }
        }
    }

    pub fn add_square(&self, k: &mut Csr, square: &Square) {
        let mut terms: Vec<(u32, f64)> = Vec::with_capacity(square.terms.len());
        for &(f, v) in &square.terms {
            terms.extend(row(&self.t, f).map(|p| (self.t.indices[p], v * self.t.vals[p])));
        }
        terms.sort_unstable_by_key(|t| t.0);
        terms.dedup_by(|next, kept| {
            let same = next.0 == kept.0;
            if same {
                kept.1 += next.1;
            }
            same
        });
        for (i, &(r, a)) in terms.iter().enumerate() {
            for &(c, b) in &terms[..=i] {
                put(k, r, c, square.factor * a * b);
            }
        }
    }

    /// `Tᵀ f`.
    pub fn gather(&self, f: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.t.ncols];
        for (r, x) in f.iter().enumerate() {
            for p in row(&self.t, r as u32) {
                out[self.t.indices[p] as usize] += self.t.vals[p] * x;
            }
        }
        out
    }

    /// `T q`.
    pub fn expand(&self, q: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.t.nrows];
        self.t.matvec(q, &mut out);
        out
    }
}

fn row(t: &Csr, f: u32) -> std::ops::Range<usize> {
    t.indptr[f as usize]..t.indptr[f as usize + 1]
}

fn put(k: &mut Csr, r: u32, c: u32, v: f64) {
    let range = row(k, r);
    let at = k.indices[range.clone()].binary_search(&c);
    k.vals[range.start + at.expect("the structure holds every pair")] += v;
}

/// The lower half of the matrix in which all members of a group meet.
fn structure(size: usize, ptr: &[usize], members: &[u32]) -> Csr {
    let mut start = vec![0usize; size + 1];
    for &q in members {
        start[q as usize + 1] += 1;
    }
    for i in 0..size {
        start[i + 1] += start[i];
    }
    let mut fill = start.clone();
    let mut groups = vec![0u32; members.len()];
    for (g, own) in ptr.windows(2).enumerate() {
        for &q in &members[own[0]..own[1]] {
            groups[fill[q as usize]] = g as u32;
            fill[q as usize] += 1;
        }
    }
    let mut out = Csr {
        nrows: size,
        ncols: size,
        indptr: vec![0],
        indices: Vec::new(),
        vals: Vec::new(),
    };
    let mut seen = vec![NONE; size];
    for r in 0..size {
        let first = out.indices.len();
        out.indices.push(r as u32);
        seen[r] = r as u32;
        for &g in &groups[start[r]..start[r + 1]] {
            let own = &members[ptr[g as usize]..ptr[g as usize + 1]];
            for &c in own.iter().take_while(|c| **c < r as u32) {
                if seen[c as usize] != r as u32 {
                    seen[c as usize] = r as u32;
                    out.indices.push(c);
                }
            }
        }
        out.indices[first..].sort_unstable();
        out.indptr.push(out.indices.len());
    }
    out.vals = vec![0.0; out.indices.len()];
    out
}
