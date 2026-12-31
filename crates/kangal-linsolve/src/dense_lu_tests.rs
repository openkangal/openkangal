// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::never;

/// Numbers without an order, the same in every run, with a diagonal that is
/// nothing: rows have to be exchanged.
fn matrix(n: usize) -> Vec<c64> {
    let at = |r: usize, c: usize| {
        let x = (r * 37 + c * 101 + r * c * 7) as f64;
        c64::new(x.sin(), (1.7 * x).cos())
    };
    let one = |i: usize| match (i % n, i / n) {
        (r, c) if r == c => c64::default(),
        (r, c) => at(r, c),
    };
    (0..n * n).map(one).collect()
}

#[test]
fn a_full_matrix_is_solved_for_several_sides() {
    for n in [1, 5, 48, 200] {
        let mut a = matrix(n);
        a[0] += if n == 1 { c64::ONE } else { c64::default() };
        let known: Vec<c64> = (0..2 * n)
            .map(|i| c64::new((i % 7) as f64 - 3.0, (i % 5) as f64))
            .collect();
        let mut x = vec![c64::default(); 2 * n];
        for (x, k) in x.chunks_mut(n).zip(known.chunks(n)) {
            for (column, k) in a.chunks(n).zip(k) {
                x.iter_mut().zip(column).for_each(|(x, a)| *x += *a * *k);
            }
        }
        let factor = DenseLu::factor(a, n, &never).unwrap();
        factor.solve(&mut x).unwrap();
        for (x, k) in x.iter().zip(&known) {
            assert!((*x - *k).norm() < 1e-9, "{n}: {x} for {k}");
        }
    }
}

#[test]
fn what_cannot_be_solved_is_an_error() {
    let nothing = vec![c64::default(); 4];
    let got = DenseLu::factor(nothing, 2, &never);
    assert_eq!(got.err(), Some(SolveError::BadDiagonal));
    let got = DenseLu::factor(vec![c64::ONE; 3], 2, &never);
    assert_eq!(got.err(), Some(SolveError::Shape));
}
