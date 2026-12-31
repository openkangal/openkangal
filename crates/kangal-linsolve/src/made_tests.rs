// SPDX-License-Identifier: AGPL-3.0-or-later
//! The size of a factor against a count of its own: the tree of elimination
//! and the length of every column, by walking the rows (Davis, Rajamanickam
//! and Sid-Lakhdar, A survey of direct methods for sparse linear systems,
//! 2016).

use super::*;
use crate::{Coo, Csr};

/// For each row the columns before it, in the order of elimination.
type Rows = Vec<Vec<usize>>;

fn parents(rows: &Rows) -> Vec<Option<usize>> {
    let mut parent = vec![None; rows.len()];
    let mut above: Vec<Option<usize>> = vec![None; rows.len()];
    for (k, row) in rows.iter().enumerate() {
        for &i in row {
            let mut at = Some(i);
            while let Some(i) = at.filter(|i| *i < k) {
                at = above[i].replace(k);
                if at.is_none() {
                    parent[i] = Some(k);
                }
            }
        }
    }
    parent
}

/// The numbers of every column with the diagonal.
fn counts(rows: &Rows) -> Vec<usize> {
    let parent = parents(rows);
    let mut count = vec![1; rows.len()];
    let mut seen: Vec<usize> = (0..rows.len()).collect();
    for (k, row) in rows.iter().enumerate() {
        for &i in row {
            let mut i = i;
            while i < k && seen[i] != k {
                count[i] += 1;
                seen[i] = k;
                i = parent[i].expect("a row above");
            }
        }
    }
    count
}

fn totals(count: &[usize]) -> (usize, usize) {
    (count.iter().sum(), count.iter().map(|c| c * c).sum())
}

/// A box of points with neighbours along the axes; the first runs fastest.
fn grid([nx, ny, nz]: [usize; 3]) -> Csr {
    let n = nx * ny * nz;
    let mut a = Coo::new(n, n);
    for i in 0..n {
        a.push(i, i, 6.5);
        let (x, y, z) = (i % nx, i / nx % ny, i / (nx * ny));
        let next = [(x + 1 < nx, 1), (y + 1 < ny, nx), (z + 1 < nz, nx * ny)];
        for (_, step) in next.into_iter().filter(|n| n.0) {
            a.push(i, i + step, -1.0);
            a.push(i + step, i, -1.0);
        }
    }
    a.to_csr()
}

/// Halves first, what lies between them last; up to eight points as they are.
fn halves(size: [usize; 3]) -> Vec<usize> {
    fn go(size: [usize; 3], lo: [usize; 3], hi: [usize; 3], out: &mut Vec<usize>) {
        let long = [0, 1, 2].map(|a| hi[a] - lo[a]);
        // The slowest axis among the longest ones.
        let axis = (0..3).rev().fold(2, |best, a| match long[a] > long[best] {
            true => a,
            false => best,
        });
        if long.iter().product::<usize>() <= 8 || long[axis] < 3 {
            return all(size, lo, hi, out);
        }
        let middle = lo[axis] + long[axis] / 2;
        let (mut end, mut begin, mut after) = (hi, lo, lo);
        end[axis] = middle;
        go(size, lo, end, out);
        begin[axis] = middle + 1;
        go(size, begin, hi, out);
        after[axis] = middle;
        end = hi;
        end[axis] = middle + 1;
        all(size, after, end, out);
    }
    fn all(size: [usize; 3], lo: [usize; 3], hi: [usize; 3], out: &mut Vec<usize>) {
        for z in lo[2]..hi[2] {
            for y in lo[1]..hi[1] {
                out.extend((lo[0]..hi[0]).map(|x| (z * size[1] + y) * size[0] + x));
            }
        }
    }
    let mut out = Vec::new();
    go(size, [0; 3], size, &mut out);
    out
}

fn rows_in(a: &Csr, order: &[usize]) -> Rows {
    let mut place = vec![0; order.len()];
    order.iter().enumerate().for_each(|(i, o)| place[*o] = i);
    let of = |(i, o): (usize, &usize)| {
        let own = &a.indices[a.indptr[*o]..a.indptr[*o + 1]];
        let own = own.iter().map(|c| place[*c as usize]);
        own.filter(|c| *c < i).collect::<Vec<usize>>()
    };
    order.iter().enumerate().map(of).collect()
}

/// Six unknowns, by hand: the entry (6, 4) comes in anew.
#[test]
fn six_unknowns() {
    let rows = vec![vec![], vec![], vec![], vec![0, 2], vec![1], vec![2, 4]];
    let above = [Some(3), Some(4), Some(3), Some(5), Some(5), None];
    assert_eq!(parents(&rows), above);
    assert_eq!(counts(&rows), [2, 2, 3, 2, 2, 1]);
    assert_eq!(totals(&counts(&rows)), (12, 26));
}

/// The sum of n, n - 1, ... squared, and of a block cut short.
#[test]
fn the_work_of_a_block() {
    for (w, h) in [(1, 1), (1, 7), (5, 5), (4, 9), (64, 300)] {
        let sum: usize = (0..w).map(|i| (h - i) * (h - i)).sum();
        assert_eq!(work(w, h), sum as f64, "{w} x {h}");
    }
    assert_eq!(work(10, 10), (10 * 11 * 21 / 6) as f64);
}

/// The counts of grids, and the analysis for the same order: it keeps some
/// zeros, so it is never below them, and not far above.
#[test]
fn grids_with_their_halves_first() {
    let known = [
        ([15, 15, 1], 2_328, 29_978),
        ([63, 63, 1], 86_408, 3_589_186),
        ([15, 15, 15], 293_801, 48_305_011),
    ];
    for (size, numbers, work) in known {
        let a = grid(size);
        let order = halves(size);
        let found = totals(&counts(&rows_in(&a, &order)));
        assert_eq!(found, (numbers, work), "{size:?}");
        let told = Analysis::with_order(&a, None, order).unwrap().size();
        assert_eq!(told.unknowns, a.nrows);
        assert!(
            told.numbers >= numbers && told.numbers < 4 * numbers,
            "{told:?}"
        );
        assert!(
            told.work >= work as f64 && told.work < 4.0 * work as f64,
            "{told:?}"
        );
    }
    let a = grid([15, 15, 1]);
    let as_they_are: Vec<usize> = (0..225).collect();
    let found = totals(&counts(&rows_in(&a, &as_they_are)));
    assert_eq!(found, (3_389, 52_907));
}

/// Three-diagonal: 2 n - 1 numbers, 4 n - 3 multiplications.
#[test]
fn a_chain() {
    let n = 50;
    let a = grid([n, 1, 1]);
    let order: Vec<usize> = (0..n).collect();
    let found = totals(&counts(&rows_in(&a, &order)));
    assert_eq!(found, (2 * n - 1, 4 * n - 3));
}

/// Other tests of this process make factors too: at least its own is there.
#[test]
fn a_factor_is_noted() {
    let a = grid([9, 9, 9]);
    let own = Analysis::of(&a).unwrap();
    own.factor(&a, &crate::never).unwrap();
    let made = take();
    assert!(made.factors >= 1);
    assert!(made.bytes >= own.bytes() && made.work >= own.size().work);
}
