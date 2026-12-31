// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the direct and the diagonal-preconditioned solver.

use super::*;
use crate::ordering::tests::solid;

/// Deterministic SPD matrix: 1D Laplacian plus a few long couplings,
/// made diagonally dominant.
fn test_matrix(n: usize) -> Coo {
    let mut c = Coo::new(n, n);
    for i in 0..n {
        c.push(i, i, 4.0 + (i % 3) as f64);
        if i + 1 < n {
            c.push(i, i + 1, -1.0);
            c.push(i + 1, i, -1.0);
        }
        if i + 5 < n {
            c.push(i, i + 5, -0.5);
            c.push(i + 5, i, -0.5);
        }
    }
    // A duplicate entry that must be summed.
    c.push(0, 0, 0.5);
    c.push(0, 0, 0.5);
    c
}

/// Dense Gaussian elimination with partial pivoting (reference).
fn dense_solve(mut a: Vec<f64>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for k in 0..n {
        let p = (k..n)
            .max_by(|&i, &j| a[i * n + k].abs().total_cmp(&a[j * n + k].abs()))
            .unwrap();
        for c in 0..n {
            a.swap(k * n + c, p * n + c);
        }
        b.swap(k, p);
        for i in k + 1..n {
            let f = a[i * n + k] / a[k * n + k];
            for c in k..n {
                a[i * n + c] -= f * a[k * n + c];
            }
            b[i] -= f * b[k];
        }
    }
    for i in (0..n).rev() {
        let mut s = b[i];
        for c in i + 1..n {
            s -= a[i * n + c] * b[c];
        }
        b[i] = s / a[i * n + i];
    }
    b
}

fn rhs(n: usize) -> Vec<f64> {
    (0..n).map(|i| ((i * 7 % 11) as f64) - 3.0).collect()
}

#[test]
fn coo_sums_duplicates() {
    let csr = test_matrix(6).to_csr();
    assert_eq!(csr.to_dense()[0], 5.0);
    assert_eq!(csr.nnz(), 6 + 2 * 5 + 2);
}

#[test]
fn cholesky_matches_dense() {
    let n = 40;
    let a = test_matrix(n).to_csr();
    let b = rhs(n);
    let want = dense_solve(a.to_dense(), b.clone());
    let got = Cholesky::factor(&a).unwrap().solve(&b).unwrap();
    let err = want
        .iter()
        .zip(&got)
        .map(|(w, g)| (w - g).abs())
        .fold(0.0, f64::max);
    assert!(err < 1e-12, "max error {err}");
}

#[test]
fn pcg_matches_dense() {
    let n = 40;
    let a = test_matrix(n).to_csr();
    let b = rhs(n);
    let want = dense_solve(a.to_dense(), b.clone());
    let r = pcg(&a, &b, 1e-12, 500).unwrap();
    let err = want
        .iter()
        .zip(&r.x)
        .map(|(w, g)| (w - g).abs())
        .fold(0.0, f64::max);
    assert!(err < 1e-9, "max error {err}, iterations {}", r.iterations);
}

#[test]
fn an_iteration_can_be_stopped() {
    let a = grid(6).to_csr();
    let b = rhs(a.nrows);
    let out = pcg_until(&a, &b, 1e-12, 500, &|| true);
    assert_eq!(out.err(), Some(SolveError::Stopped));
}

#[test]
fn indefinite_is_rejected() {
    let mut c = Coo::new(2, 2);
    c.push(0, 0, 1.0);
    c.push(1, 1, -1.0);
    let a = c.to_csr();
    assert_eq!(
        Cholesky::factor(&a).err(),
        Some(SolveError::NotPositiveDefinite)
    );
    assert_eq!(
        pcg(&a, &[1.0, 1.0], 1e-8, 10).err(),
        Some(SolveError::BadDiagonal)
    );
}

/// The 7-point Laplacian of an `n` x `n` x `n` grid, with a value per point
/// on the diagonal: enough fill for wide supernodes.
fn grid(n: usize) -> Coo {
    let mut c = Coo::new(n * n * n, n * n * n);
    let id = |i: usize, j: usize, k: usize| i + n * (j + n * k);
    for k in 0..n {
        for j in 0..n {
            for i in 0..n {
                let a = id(i, j, k);
                c.push(a, a, 6.1 + (a % 7) as f64 * 0.1);
                let ahead = [
                    (i + 1 < n).then(|| id(i + 1, j, k)),
                    (j + 1 < n).then(|| id(i, j + 1, k)),
                    (k + 1 < n).then(|| id(i, j, k + 1)),
                ];
                for b in ahead.into_iter().flatten() {
                    c.push(a, b, -1.0);
                    c.push(b, a, -1.0);
                }
            }
        }
    }
    c
}

/// Three dimensions make supernodes wider than a panel: the solution must
/// satisfy the equations to rounding.
#[test]
fn the_supernodal_factor_solves_a_grid() {
    let a = grid(20).to_csr();
    let b = rhs(a.nrows);
    let analysis = Analysis::of(&a).unwrap();
    assert!(analysis.bytes() > 8 * a.nnz() / 2, "the factor has fill");
    let x = analysis.factor(&a, &never).unwrap().solve(&b).unwrap();
    let mut y = vec![0.0; a.nrows];
    a.matvec(&x, &mut y);
    let worst = y.iter().zip(&b).map(|(y, b)| (y - b).abs());
    let worst = worst.fold(0.0, f64::max);
    assert!(worst < 1e-11, "residual {worst}");
}

/// A negative pivot deep in a supernodal factor is found, not hidden.
#[test]
fn an_indefinite_grid_is_rejected() {
    let mut c = grid(20);
    c.push(700, 700, -20.0);
    assert_eq!(
        Cholesky::factor(&c.to_csr()).err(),
        Some(SolveError::NotPositiveDefinite)
    );
}

/// `stopped` ends the factorisation between two of its steps and the
/// iteration between two iterations.
#[test]
fn a_solution_can_be_stopped() {
    use std::cell::Cell;
    let a = grid(24).to_csr();
    let asked = Cell::new(0);
    let second = || {
        asked.set(asked.get() + 1);
        asked.get() > 1
    };
    let out = Analysis::of(&a).unwrap().factor(&a, &second);
    assert_eq!(out.err(), Some(SolveError::Stopped));
    assert_eq!(asked.get(), 2, "stopped inside, not before the start");

    struct Same;
    impl Preconditioner for Same {
        fn precondition(&self, r: &[f64], z: &mut [f64]) {
            z.copy_from_slice(r);
        }
    }
    asked.set(0);
    let out = pcg_with(&a, &Same, &rhs(a.nrows), 1e-12, 500, &second);
    assert_eq!(out.err(), Some(SolveError::Stopped));
    assert_eq!(asked.get(), 2);
}

/// Too few iterations are an error, not a poor solution.
#[test]
fn an_unfinished_iteration_is_an_error() {
    let a = grid(8).to_csr();
    let out = pcg(&a, &rhs(a.nrows), 1e-12, 3);
    assert!(matches!(out, Err(SolveError::NoConvergence(r)) if r > 1e-12));
}

/// Several right sides at once, on a matrix with branches, against the
/// residual.
#[test]
fn many_right_sides_are_solved_at_once() {
    let a = solid([11, 10, 9], false);
    let factor = Cholesky::factor(&a).unwrap();
    let sides: Vec<Vec<f64>> = (0..19)
        .map(|k| {
            (0..a.nrows)
                .map(|i| ((i * 7 + k * 5) % 11) as f64)
                .collect()
        })
        .collect();
    let all = factor.solve_all(&sides).unwrap();
    for (b, x) in sides.iter().zip(&all) {
        let mut ax = vec![0.0; a.nrows];
        a.matvec(x, &mut ax);
        let off = b.iter().zip(&ax).map(|(b, y)| (b - y).abs());
        assert!(off.fold(0.0, f64::max) < 1e-10);
    }
    let one = factor.solve(&sides[3]).unwrap();
    assert!(one.iter().zip(&all[3]).all(|(a, b)| (a - b).abs() < 1e-13));
}

/// The answers to the forces of a border are those of single solutions, also
/// of forces on parts that nothing joins, equal ones and none at all.
#[test]
fn a_border_gets_its_answers() {
    for (n, split) in [([9, 8, 8], false), ([10, 7, 7], true), ([2, 1, 1], false)] {
        let a = solid(n, split);
        let mut b = Coo::new(150, a.nrows);
        for r in 0..149 {
            for k in 0..4 {
                b.push(r, (r / 2 * 37 + k * 5) % a.nrows, 1.0 + k as f64);
            }
        }
        let b = b.to_csr();
        let analysis = Analysis::bordered(&a, &b).unwrap();
        let (factor, response) = analysis.factor_bordered(&a, &b, &never).unwrap();
        assert_eq!(response.count, 150);
        let rows = b.to_dense();
        let rows: Vec<Vec<f64>> = rows.chunks(a.nrows).map(<[f64]>::to_vec).collect();
        let answers = factor.solve_all(&rows).unwrap();
        for (r, row) in rows.iter().enumerate() {
            for (c, answer) in answers.iter().enumerate() {
                let want = dot(row, answer);
                let got = response.values[r * 150 + c];
                assert!((got - want).abs() < 1e-12, "{r} {c}: {got} {want}");
            }
        }
        assert_eq!(analysis.factor(&a, &never).err(), Some(SolveError::Shape));
    }
}

/// The full factor solves, and its inverse is one, across several panels.
#[test]
fn a_full_matrix_and_its_inverse() {
    let a = solid([5, 5, 5], false);
    let n = a.nrows;
    let full = a.to_dense();
    let factor = DenseCholesky::factor(full.clone(), n, &never).unwrap();
    let b = rhs(n);
    let mut x = b.clone();
    factor.solve(&mut x);
    let mut y = vec![0.0; n];
    dense_product(&full, &x, &mut y);
    assert!(b.iter().zip(&y).all(|(b, y)| (b - y).abs() < 1e-11));
    let inverse = factor.inverse(&never).unwrap();
    dense_product(&inverse, &b, &mut y);
    assert!(x.iter().zip(&y).all(|(x, y)| (x - y).abs() < 1e-13));
    let mut bad = full;
    bad[(n + 1) * (n - 1)] = -1.0;
    let refused = DenseCholesky::factor(bad, n, &never).err();
    assert_eq!(refused, Some(SolveError::NotPositiveDefinite));
}

/// The numbers do not depend on how many threads there are.
#[test]
fn any_number_of_threads_gives_the_same() {
    let a = solid([12, 11, 10], false);
    let b = rhs(a.nrows);
    let solved = |threads: usize| {
        limit_threads(threads);
        Cholesky::factor(&a).unwrap().solve(&b).unwrap()
    };
    let _alone = crate::parallel::tests::THREADS.lock();
    let one = solved(1);
    assert!([2, 3, usize::MAX].iter().all(|n| solved(*n) == one));
}

/// Numbers whose squares have no room are refused: the remainder against an
/// infinite size would look like none.
#[test]
fn a_right_side_too_large_to_measure_is_not_converged() {
    let a = test_matrix(10).to_csr();
    for bad in [1e160, f64::INFINITY, f64::NAN] {
        let mut b = rhs(10);
        b[3] = bad;
        assert!(matches!(
            pcg(&a, &b, 1e-10, 100),
            Err(SolveError::NoConvergence(_))
        ));
    }
}

#[test]
fn a_diagonal_that_is_no_number_is_refused() {
    for bad in [f64::INFINITY, f64::NAN, 0.0, -1.0] {
        let mut a = test_matrix(4).to_csr();
        let at = a.position(2, 2).unwrap();
        a.vals[at] = bad;
        let got = pcg(&a, &rhs(4), 1e-10, 100);
        assert_eq!(got.unwrap_err(), SolveError::BadDiagonal);
    }
}
