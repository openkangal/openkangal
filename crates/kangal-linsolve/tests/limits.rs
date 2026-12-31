// SPDX-License-Identifier: AGPL-3.0-or-later
//! The memory set for the whole program holds for a factor nobody measured
//! beforehand (docs/design/simulation-core.md, "Threads and memory"). In a
//! program of its own: the limit would refuse the factors of other tests.

use kangal_linsolve::{Cholesky, Csr, SolveError};

/// 4 on the diagonal.
fn diagonal(n: usize) -> Csr {
    Csr {
        nrows: n,
        ncols: n,
        indptr: (0..=n).collect(),
        indices: (0..n as u32).collect(),
        vals: vec![4.0; n],
    }
}

#[test]
fn a_factor_above_the_memory_is_refused() {
    let a = diagonal(50);
    let usual = Cholesky::factor(&a).unwrap();
    assert_eq!(usual.solve(&[8.0; 50]).unwrap(), vec![2.0; 50]);
    kangal_limits::limit_memory(100);
    let refused = Cholesky::factor(&a).err();
    assert!(matches!(refused, Some(SolveError::TooLarge(n)) if n >= 400));
}
