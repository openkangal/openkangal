// SPDX-License-Identifier: AGPL-3.0-or-later
//! A matrix as a short sum of columns times rows, found from a few of its own
//! rows and columns (adaptive cross approximation: M. Bebendorf, Numer. Math.
//! 86 (2000) 565). Design: `docs/design/sound.md`, "Large skins".

use kangal_linsolve::c64;

pub(super) struct LowRank {
    rows: usize,
    columns: usize,
    /// The columns, one after the other, and the rows that go with them.
    left: Vec<c64>,
    right: Vec<c64>,
}

/// Rows looked at once it seems to be done: a part of the matrix that the
/// rows so far know nothing of would be missed otherwise.
const LOOKS: usize = 4;

fn size(v: &[c64]) -> f64 {
    v.iter().map(|v| v.norm_sqr()).sum::<f64>().sqrt()
}

/// The place of the largest value that `may` be taken.
fn largest(v: &[c64], may: impl Fn(usize) -> bool) -> Option<usize> {
    let own = v.iter().enumerate().filter(|(i, _)| may(*i));
    own.max_by(|a, b| a.1.norm_sqr().total_cmp(&b.1.norm_sqr()))
        .map(|m| m.0)
}

impl LowRank {
    /// The matrix whose entries `of` gives, to about `error` of its size.
    /// `None` when a sum that is shorter than half of it will not do.
    pub(super) fn of(
        [rows, columns]: [usize; 2],
        error: f64,
        of: impl Fn(usize, usize) -> c64,
    ) -> Option<LowRank> {
        let mut out = LowRank {
            rows,
            columns,
            left: Vec::new(),
            right: Vec::new(),
        };
        let most = rows.min(columns) / 2;
        let mut used = vec![false; rows];
        // The square of the size of the sum.
        let mut whole = 0.0f64;
        let (mut row, mut looks) = (0, 0);
        loop {
            used[row] = true;
            let mut across: Vec<c64> = (0..columns).map(|j| of(row, j)).collect();
            out.take_from_row(row, &mut across);
            let pivot = largest(&across, |_| true)?;
            let by = across[pivot];
            // A row that is there already, up to the error, counts as a look.
            let own = size(&across) * (rows as f64).sqrt();
            let mut next = None;
            if by.norm() > 0.0 && own > error * whole.max(0.0).sqrt() {
                if out.rank() == most {
                    return None;
                }
                across.iter_mut().for_each(|v| *v /= by);
                let mut down: Vec<c64> = (0..rows).map(|i| of(i, pivot)).collect();
                out.take_from_column(pivot, &mut down);
                let one = size(&across) * size(&down);
                whole += one * one + 2.0 * out.with(&down, &across);
                next = largest(&down, |i| !used[i]);
                out.left.extend(down);
                out.right.extend(across);
                looks = if one <= error * whole.max(0.0).sqrt() {
                    looks + 1
                } else {
                    0
                };
            } else {
                looks += 1;
            }
            if looks > LOOKS {
                return Some(out);
            }
            if looks > 0 {
                // One far from the others.
                let far = (looks * rows / (LOOKS + 1) + row) % rows;
                next = (0..rows).map(|i| (far + i) % rows).find(|i| !used[*i]);
            }
            match next {
                Some(i) => row = i,
                None => return Some(out),
            }
        }
    }

    pub(super) fn rank(&self) -> usize {
        self.left.len() / self.rows
    }

    fn terms(&self) -> impl Iterator<Item = (&[c64], &[c64])> {
        let right = self.right.chunks_exact(self.columns);
        self.left.chunks_exact(self.rows).zip(right)
    }

    fn take_from_row(&self, row: usize, across: &mut [c64]) {
        for (l, r) in self.terms() {
            let by = l[row];
            across.iter_mut().zip(r).for_each(|(a, r)| *a -= by * *r);
        }
    }

    fn take_from_column(&self, column: usize, down: &mut [c64]) {
        for (l, r) in self.terms() {
            let by = r[column];
            down.iter_mut().zip(l).for_each(|(d, l)| *d -= by * *l);
        }
    }

    /// The product of the sum so far with one more term.
    fn with(&self, down: &[c64], across: &[c64]) -> f64 {
        let dot = |a: &[c64], b: &[c64]| {
            let each = a.iter().zip(b).map(|(a, b)| a.conj() * *b);
            each.fold(c64::default(), |sum, v| sum + v)
        };
        let each = self
            .terms()
            .map(|(l, r)| (dot(l, down) * dot(r, across)).re);
        each.sum()
    }

    /// Adds the product with `x` to `y`.
    pub(super) fn add_product(&self, x: &[c64], y: &mut [c64]) {
        for (l, r) in self.terms() {
            let mut by = c64::default();
            r.iter().zip(x).for_each(|(r, x)| by += *r * *x);
            y.iter_mut().zip(l).for_each(|(y, l)| *y += *l * by);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worst(m: &LowRank, of: impl Fn(usize, usize) -> c64) -> f64 {
        let (mut most, mut all) = (0.0f64, 0.0f64);
        for j in 0..m.columns {
            let mut x = vec![c64::default(); m.columns];
            x[j] = c64::new(1.0, 0.0);
            let mut y = vec![c64::default(); m.rows];
            m.add_product(&x, &mut y);
            for (i, y) in y.iter().enumerate() {
                most = most.max((y - of(i, j)).norm());
                all = all.max(of(i, j).norm());
            }
        }
        most / all
    }

    #[test]
    fn waves_between_places_far_apart_are_a_short_sum() {
        let of = |i: usize, j: usize| {
            let r = 3.0 + 0.01 * i as f64 + 0.013 * j as f64;
            c64::from_polar(1.0 / r, -2.0 * r)
        };
        let m = LowRank::of([90, 70], 1e-5, of).unwrap();
        assert!(m.rank() < 12, "{}", m.rank());
        assert!(worst(&m, of) < 1e-4);
    }

    /// Two parts that know nothing of each other, and nothing at all.
    #[test]
    fn a_part_the_first_rows_do_not_show_is_found() {
        let one = |on: bool| c64::new(f64::from(u8::from(on)), 0.0);
        let of = |i: usize, j: usize| one((i < 40) == (j < 30));
        let m = LowRank::of([80, 60], 1e-5, of).unwrap();
        assert_eq!(m.rank(), 2);
        assert!(worst(&m, of) < 1e-12);
        let none = LowRank::of([80, 60], 1e-5, |_, _| c64::default()).unwrap();
        assert_eq!(none.rank(), 0);
        assert!(LowRank::of([30, 30], 1e-5, |i, j| one(i == j)).is_none());
    }
}
