// SPDX-License-Identifier: AGPL-3.0-or-later
//! A symmetric matrix as its lower triangle by columns, in the order of
//! elimination. Design: `docs/design/simulation-core.md`.

use crate::number::Number;
use crate::Csr;

/// Numbers on the structure of a matrix, in the order of its values.
#[derive(Clone, Copy)]
pub(crate) struct Entries<'a, T> {
    pub pattern: &'a Csr,
    pub values: &'a [T],
}

impl<'a> From<&'a Csr> for Entries<'a, f64> {
    fn from(a: &'a Csr) -> Self {
        Entries {
            pattern: a,
            values: &a.vals,
        }
    }
}

pub(crate) struct Lower<T> {
    pub ptr: Vec<usize>,
    pub rows: Vec<usize>,
    pub vals: Vec<T>,
}

impl<T: Number> Lower<T> {
    /// The lower triangle of `a`, followed by the rows of `border`, with row
    /// and column `i` moved to `place[i]`.
    pub fn permuted(a: Entries<T>, border: Option<Entries<T>>, place: &[usize]) -> Lower<T> {
        let of = |e: Entries<T>, r: usize, first: usize, out: &mut dyn FnMut(usize, usize, T)| {
            let m = e.pattern;
            for k in m.indptr[r]..m.indptr[r + 1] {
                let c = m.indices[k] as usize;
                if c <= first + r {
                    let (p, q) = (place[first + r], place[c]);
                    out(p.max(q), p.min(q), e.values[k]);
                }
            }
        };
        let entries = |out: &mut dyn FnMut(usize, usize, T)| {
            (0..a.pattern.nrows).for_each(|r| of(a, r, 0, out));
            if let Some(b) = border {
                (0..b.pattern.nrows).for_each(|r| of(b, r, a.pattern.nrows, out));
            }
        };
        let size = place.len();
        let mut ptr = vec![0; size + 1];
        entries(&mut |_, c, _| ptr[c + 1] += 1);
        for i in 0..size {
            ptr[i + 1] += ptr[i];
        }
        let mut at = ptr.clone();
        let mut rows = vec![0; ptr[size]];
        let mut vals = vec![T::default(); ptr[size]];
        entries(&mut |r, c, v| {
            rows[at[c]] = r;
            vals[at[c]] = v;
            at[c] += 1;
        });
        Lower { ptr, rows, vals }
    }
}
