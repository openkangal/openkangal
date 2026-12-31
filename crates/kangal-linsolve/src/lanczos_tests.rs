// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the Lanczos method on matrices whose eigenvalues are known.

use super::*;
use crate::never;

/// `A = diag(a)`, `M = diag(m)`: the eigenvalues are `m / a`.
struct Diagonals {
    a: Vec<f64>,
    m: Vec<f64>,
}

impl Pencil for Diagonals {
    fn size(&self) -> usize {
        self.a.len()
    }
    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        Ok(b.iter().zip(&self.a).map(|(b, a)| b / a).collect())
    }
    fn mass(&self, x: &[f64], y: &mut [f64]) {
        for ((y, x), m) in y.iter_mut().zip(x).zip(&self.m) {
            *y = x * m;
        }
    }
}

/// 200 unknowns with the frequencies 1, 1, 1, 2, 3, 3, 4, 5, ...
fn multiple() -> Diagonals {
    let mut lambda = vec![1.0, 1.0, 1.0, 2.0, 3.0, 3.0];
    lambda.extend((4..198).map(f64::from));
    let m: Vec<f64> = (0..200).map(|i| 1.0 + (i % 5) as f64).collect();
    Diagonals {
        a: lambda.iter().zip(&m).map(|(l, m)| l * m).collect(),
        m,
    }
}

#[test]
fn repeated_eigenvalues_are_all_found() {
    let p = multiple();
    let pairs = largest_pairs(&p, &[], 7, &never).unwrap();
    let got: Vec<f64> = pairs.iter().map(|q| 1.0 / q.theta).collect();
    for (g, w) in got.iter().zip([1.0, 1.0, 1.0, 2.0, 3.0, 3.0, 4.0]) {
        assert!((g - w).abs() < 1e-9, "{got:?}");
    }
    let mut m = vec![0.0; p.size()];
    for (i, a) in pairs.iter().enumerate() {
        p.mass(&a.vector, &mut m);
        for (j, b) in pairs.iter().enumerate() {
            let want = if i == j { 1.0 } else { 0.0 };
            assert!((dot(&b.vector, &m) - want).abs() < 1e-9, "{i} {j}");
        }
    }
}

/// Vectors that are known already do not come back.
#[test]
fn known_vectors_are_left_out() {
    let p = multiple();
    let unit = |i: usize| {
        let mut v = vec![0.0; p.size()];
        v[i] = 1.0;
        v
    };
    // The last one depends on the others.
    let mut both = unit(0);
    both[3] = 2.0;
    let known = orthonormal(&p, vec![unit(0), unit(3), both]);
    assert_eq!(known.len(), 2);
    let pairs = largest_pairs(&p, &known, 4, &never).unwrap();
    for (q, w) in pairs.iter().zip([1.0, 1.0, 3.0, 3.0]) {
        assert!((1.0 / q.theta - w).abs() < 1e-9);
    }
}

/// Each of the pairs, left out of the list, is found again and stands in its
/// place; with nothing missing the list stays.
#[test]
fn a_pair_that_was_left_out_is_found() {
    let p = multiple();
    let whole = largest_pairs(&p, &[], 7, &never).unwrap();
    let again = with_missed(&p, &[], whole.clone(), 7, &never).unwrap();
    for (a, b) in again.iter().zip(&whole) {
        assert_eq!(a.vector, b.vector);
    }
    let more = largest_pairs(&p, &[], 8, &never).unwrap();
    for out in 0..7 {
        let mut some = more.clone();
        some.remove(out);
        let got = with_missed(&p, &[], some, 7, &never).unwrap();
        for (a, b) in got.iter().zip(&whole) {
            assert!((a.theta / b.theta - 1.0).abs() < 1e-9, "without {out}");
        }
    }
}

/// More modes alike than the search has starting vectors.
#[test]
fn an_eigenvalue_that_occurs_nine_times_is_found_nine_times() {
    let mut a = vec![1.0; 9];
    a.extend((2..200).map(f64::from));
    let m = vec![1.0; a.len()];
    let pairs = largest_pairs(&Diagonals { a, m }, &[], 10, &never).unwrap();
    let got: Vec<f64> = pairs.iter().map(|q| 1.0 / q.theta).collect();
    println!("{got:?}");
    assert!(got[..9].iter().all(|g| (g - 1.0).abs() < 1e-9), "{got:?}");
    assert!((got[9] - 2.0).abs() < 1e-9, "{got:?}");
}

/// The same from many starts, with clusters of every size in the way: none is
/// ever overlooked.
#[test]
fn clusters_of_many_sizes_are_found_whole() {
    for alike in [5, 6, 8, 12, 17] {
        for size in [60, 150, 401] {
            let mut a = vec![1.0; alike];
            a.extend((0..size).map(|i| 1.3 + 0.05 * f64::from(i)));
            let m = vec![1.0; a.len()];
            let count = alike + 2;
            let pairs = largest_pairs(&Diagonals { a, m }, &[], count, &never).unwrap();
            assert_eq!(pairs.len(), count);
            let got: Vec<f64> = pairs.iter().map(|q| 1.0 / q.theta).collect();
            let want = std::iter::repeat_n(1.0, alike).chain([1.3, 1.35]);
            for (g, w) in got.iter().zip(want) {
                assert!((g - w).abs() < 1e-9, "{alike} of {size}: {got:?}");
            }
        }
    }
}

/// More modes than unknowns: all of them, once.
#[test]
fn a_small_problem_gives_every_mode() {
    let p = Diagonals {
        a: vec![1.0, 2.0, 2.0, 2.0, 2.0, 2.0, 7.0],
        m: vec![1.0; 7],
    };
    let pairs = largest_pairs(&p, &[], 20, &never).unwrap();
    let got: Vec<f64> = pairs.iter().map(|q| 1.0 / q.theta).collect();
    assert_eq!(got.len(), 7, "{got:?}");
    for (g, w) in got.iter().zip(&p.a) {
        assert!((g - w).abs() < 1e-9, "{got:?}");
    }
}

#[test]
fn the_modes_can_be_stopped() {
    let out = largest_pairs(&multiple(), &[], 3, &|| true);
    assert_eq!(out.err(), Some(SolveError::Stopped));
}

/// A remainder that is no number is no small one.
#[test]
fn a_broken_solution_gives_no_modes() {
    struct Broken(Diagonals, std::cell::Cell<usize>);
    impl Pencil for Broken {
        fn size(&self) -> usize {
            self.0.size()
        }
        fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
            let mut x = self.0.solve(b)?;
            self.1.set(self.1.get() + 1);
            if self.1.get() > 5 {
                x[7] = f64::NAN;
            }
            Ok(x)
        }
        fn mass(&self, x: &[f64], y: &mut [f64]) {
            self.0.mass(x, y);
        }
    }
    let p = Broken(multiple(), std::cell::Cell::new(0));
    assert!(largest_pairs(&p, &[], 7, &never).is_err());
}
