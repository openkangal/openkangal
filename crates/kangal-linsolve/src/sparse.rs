// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sparse matrices of single numbers: triplets ([`Coo`]) and compressed rows
//! ([`Csr`]). Design: `docs/design/simulation-core.md`.

/// Coordinate-format builder.
#[derive(Clone, Debug, Default)]
pub struct Coo {
    pub nrows: usize,
    pub ncols: usize,
    pub rows: Vec<u32>,
    pub cols: Vec<u32>,
    pub vals: Vec<f64>,
}

impl Coo {
    pub fn new(nrows: usize, ncols: usize) -> Self {
        Coo {
            nrows,
            ncols,
            ..Coo::default()
        }
    }

    /// Add `v` to entry `(r, c)`.
    pub fn push(&mut self, r: usize, c: usize, v: f64) {
        debug_assert!(r < self.nrows && c < self.ncols);
        self.rows.push(r as u32);
        self.cols.push(c as u32);
        self.vals.push(v);
    }

    /// Convert to CSR: sorted columns per row, duplicates summed.
    pub fn to_csr(&self) -> Csr {
        // The entries of each row, in the order they came.
        let mut start = vec![0usize; self.nrows + 1];
        for &r in &self.rows {
            start[r as usize + 1] += 1;
        }
        for r in 0..self.nrows {
            start[r + 1] += start[r];
        }
        let mut fill = start.clone();
        let mut entries = vec![(0u32, 0.0f64); self.vals.len()];
        for ((&r, &c), &v) in self.rows.iter().zip(&self.cols).zip(&self.vals) {
            entries[fill[r as usize]] = (c, v);
            fill[r as usize] += 1;
        }
        let mut out = Csr {
            nrows: self.nrows,
            ncols: self.ncols,
            indptr: vec![0],
            indices: Vec::new(),
            vals: Vec::new(),
        };
        for r in 0..self.nrows {
            let row = &mut entries[start[r]..start[r + 1]];
            row.sort_by_key(|e| e.0);
            let first = out.indices.len();
            for &(c, v) in row.iter() {
                if out.indices.len() > first && out.indices[out.indices.len() - 1] == c {
                    let last = out.vals.len() - 1;
                    out.vals[last] += v;
                } else {
                    out.indices.push(c);
                    out.vals.push(v);
                }
            }
            out.indptr.push(out.indices.len());
        }
        out
    }
}

/// Compressed sparse row matrix.
#[derive(Clone, Debug)]
pub struct Csr {
    pub nrows: usize,
    pub ncols: usize,
    pub indptr: Vec<usize>,
    pub indices: Vec<u32>,
    pub vals: Vec<f64>,
}

impl Csr {
    pub fn nnz(&self) -> usize {
        self.vals.len()
    }

    /// Where entry `(r, c)` is stored; the columns of a row rise.
    pub fn position(&self, r: usize, c: usize) -> Option<usize> {
        let row = self.indptr[r]..self.indptr[r + 1];
        let k = self.indices[row.clone()].binary_search(&(c as u32)).ok()?;
        Some(row.start + k)
    }

    /// `A + B`, two matrices of one size; entries of either are kept, zero
    /// or not.
    pub fn sum(&self, other: &Csr) -> Csr {
        debug_assert!(self.nrows == other.nrows && self.ncols == other.ncols);
        let mut out = Csr {
            nrows: self.nrows,
            ncols: self.ncols,
            indptr: vec![0],
            indices: Vec::with_capacity(self.nnz() + other.nnz()),
            vals: Vec::with_capacity(self.nnz() + other.nnz()),
        };
        for r in 0..self.nrows {
            let (mut p, mut q) = (self.indptr[r], other.indptr[r]);
            let (last, others) = (self.indptr[r + 1], other.indptr[r + 1]);
            while p < last || q < others {
                let own = self.indices[..last].get(p).copied().unwrap_or(u32::MAX);
                let theirs = other.indices[..others].get(q).copied().unwrap_or(u32::MAX);
                let mut v = 0.0;
                if own <= theirs {
                    v += self.vals[p];
                    p += 1;
                }
                if theirs <= own {
                    v += other.vals[q];
                    q += 1;
                }
                out.indices.push(own.min(theirs));
                out.vals.push(v);
            }
            out.indptr.push(out.indices.len());
        }
        out
    }

    /// `y = A x`.
    pub fn matvec(&self, x: &[f64], y: &mut [f64]) {
        for r in 0..self.nrows {
            let mut s = 0.0;
            for k in self.indptr[r]..self.indptr[r + 1] {
                s += self.vals[k] * x[self.indices[k] as usize];
            }
            y[r] = s;
        }
    }

    /// The largest sum of `|a| |x|` over a row: the rounding of `A x` is a
    /// small multiple of the machine precision times this.
    pub fn largest_row_magnitude(&self, x: &[f64]) -> f64 {
        (0..self.nrows)
            .map(|r| {
                let row = self.indptr[r]..self.indptr[r + 1];
                row.map(|k| (self.vals[k] * x[self.indices[k] as usize]).abs())
                    .sum()
            })
            .fold(0.0, f64::max)
    }

    /// Main diagonal (zero where absent).
    pub fn diagonal(&self) -> Vec<f64> {
        let mut d = vec![0.0; self.nrows.min(self.ncols)];
        for (r, dr) in d.iter_mut().enumerate() {
            for k in self.indptr[r]..self.indptr[r + 1] {
                if self.indices[k] as usize == r {
                    *dr += self.vals[k];
                }
            }
        }
        d
    }

    /// Row-major dense copy; for tests and tiny systems.
    pub fn to_dense(&self) -> Vec<f64> {
        let mut m = vec![0.0; self.nrows * self.ncols];
        for r in 0..self.nrows {
            for k in self.indptr[r]..self.indptr[r + 1] {
                m[r * self.ncols + self.indices[k] as usize] += self.vals[k];
            }
        }
        m
    }
}
