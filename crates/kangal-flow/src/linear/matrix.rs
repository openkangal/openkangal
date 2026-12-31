// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sparse matrix whose entries stand where cells share a face.

use super::ROW;
use crate::parallel;
use std::sync::Arc;

/// Which entries a matrix has.
#[derive(Debug, Default)]
pub(crate) struct Pattern {
    pub start: Vec<u32>,
    pub cols: Vec<u32>,
    /// The place of each diagonal entry.
    pub diag: Vec<u32>,
    /// For each pair the pattern was made of: the places of (a, b) and (b, a).
    pub pairs: Vec<[u32; 2]>,
    /// Rows that follow each other, each bound to the next: the first and one past the last.
    /// They are solved together, for between flat cells most of what is bound goes this way.
    pub columns: Vec<[u32; 2]>,
}

impl Pattern {
    pub fn new(n: usize, pairs: impl Iterator<Item = (u32, u32)> + Clone) -> Arc<Pattern> {
        Pattern::with_columns(n, pairs, &[])
    }

    /// The same with rows that are solved together, the last ones, column after column.
    pub fn with_columns(
        n: usize,
        pairs: impl Iterator<Item = (u32, u32)> + Clone,
        columns: &[[u32; 2]],
    ) -> Arc<Pattern> {
        let mut entries: Vec<(u32, u32)> = (0..n as u32).map(|i| (i, i)).collect();
        entries.extend(pairs.clone().flat_map(|(a, b)| [(a, b), (b, a)]));
        entries.sort_unstable();
        entries.dedup();
        let mut start = vec![0u32; n + 1];
        for (row, _) in &entries {
            start[*row as usize + 1] += 1;
        }
        for i in 0..n {
            start[i + 1] += start[i];
        }
        let cols: Vec<u32> = entries.iter().map(|e| e.1).collect();
        let place = |row: u32, col: u32| {
            let (lo, hi) = (start[row as usize], start[row as usize + 1]);
            let at = cols[lo as usize..hi as usize].binary_search(&col);
            lo + at.expect("the entry was put in") as u32
        };
        let diag = (0..n as u32).map(|i| place(i, i)).collect();
        let pairs = pairs.map(|(a, b)| [place(a, b), place(b, a)]).collect();
        Arc::new(Pattern {
            start,
            cols,
            diag,
            pairs,
            columns: columns.to_vec(),
        })
    }

    pub fn rows(&self) -> usize {
        self.diag.len()
    }

    pub fn row(&self, i: usize) -> std::ops::Range<usize> {
        self.start[i] as usize..self.start[i + 1] as usize
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Matrix {
    pub pattern: Arc<Pattern>,
    pub values: Vec<f64>,
}

impl Matrix {
    pub fn zero(pattern: &Arc<Pattern>) -> Matrix {
        Matrix {
            pattern: pattern.clone(),
            values: vec![0.0; pattern.cols.len()],
        }
    }

    pub fn clear(&mut self) {
        self.values.fill(0.0);
    }

    pub fn add_diag(&mut self, i: usize, v: f64) {
        self.values[self.pattern.diag[i] as usize] += v;
    }

    pub fn diag(&self, i: usize) -> f64 {
        self.values[self.pattern.diag[i] as usize]
    }

    /// Cell `a` of the pair feels `ab` times the difference to `b`, and the
    /// other way round: rows sum to zero.
    pub fn add_pair(&mut self, pair: usize, a: u32, b: u32, ab: f64, ba: f64) {
        let [up, low] = self.pattern.pairs[pair];
        self.values[up as usize] -= ab;
        self.values[low as usize] -= ba;
        self.add_diag(a as usize, ab);
        self.add_diag(b as usize, ba);
    }

    /// Takes everything out of a row but its diagonal.
    pub fn fix(&mut self, i: usize) {
        let diag = self.diag(i);
        let row = self.pattern.row(i);
        self.values[row].fill(0.0);
        self.add_diag(i, diag);
    }

    fn row_times(&self, i: usize, x: &[f64]) -> f64 {
        let row = self.pattern.row(i);
        (self.pattern.cols[row.clone()].iter())
            .zip(&self.values[row])
            .map(|(c, v)| v * x[*c as usize])
            .sum()
    }

    pub fn times(&self, x: &[f64], out: &mut [f64]) {
        parallel::fill(out, ROW, |i| self.row_times(i, x));
    }

    /// `b - A x`
    pub fn residual(&self, b: &[f64], x: &[f64], out: &mut [f64]) {
        parallel::fill(out, ROW, |i| b[i] - self.row_times(i, x));
    }
}
