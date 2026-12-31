// SPDX-License-Identifier: AGPL-3.0-or-later
//! The double precision around a rough solver, with rough solvers of every
//! kind: `outer` ends with the exact solution or says that it cannot.

use super::*;
use crate::{Coo, Csr};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Springs in a row, every second one `soft`; the first point is held.
fn springs(n: usize, soft: f64) -> Csr {
    let mut a = Coo::new(n, n);
    for i in 0..n {
        let k = if i % 2 == 0 { 1.0 } else { soft };
        a.push(i, i, k);
        if i > 0 {
            a.push(i - 1, i - 1, k);
            a.push(i, i - 1, -k);
            a.push(i - 1, i, -k);
        }
    }
    a.to_csr()
}

/// The exact solution made wrong by `error`, and gone after `lives` calls.
struct Rough {
    factor: crate::Cholesky,
    error: f64,
    lives: AtomicUsize,
}

impl Rough {
    fn of(a: &Csr, error: f64, lives: usize) -> Rough {
        Rough {
            factor: crate::Analysis::of(a)
                .unwrap()
                .factor(a, &crate::never)
                .unwrap(),
            error,
            lives: AtomicUsize::new(lives),
        }
    }
}

impl Prepared for Rough {
    fn near(
        &self,
        r: &[f64],
        z: &mut [f64],
        aim: Aim,
        _: &dyn Fn() -> bool,
    ) -> Result<Near, Declined> {
        if self.lives.fetch_sub(1, Relaxed) == 0 {
            return Err(Declined::Lost);
        }
        z.copy_from_slice(&self.factor.solve(r).unwrap());
        let energy = crate::dot(r, z);
        if energy <= aim.enough {
            return Ok(Near { energy, rounds: 0 });
        }
        // Another error at each place.
        for (i, z) in z.iter_mut().enumerate() {
            *z *= 1.0 + self.error * ((i * 7919 % 13) as f64 / 6.0 - 1.0);
        }
        Ok(Near { energy, rounds: 1 })
    }
    fn name(&self) -> &str {
        "rough"
    }
}

fn right(n: usize) -> Vec<f64> {
    (0..n).map(|i| 1.0 + (i % 5) as f64).collect()
}

#[test]
fn a_rough_solver_gives_an_exact_solution() {
    let a = springs(300, 1e-4);
    let b = right(300);
    let exact = Rough::of(&a, 0.0, 9).factor.solve(&b).unwrap();
    for error in [1e-6, 1e-4, 1e-3] {
        let found = outer(&a, &Rough::of(&a, error, 1000), &b, 1e-10, &crate::never).unwrap();
        for (x, y) in found.x.iter().zip(&exact) {
            assert!((x - y).abs() < 1e-7 * exact[299].abs(), "{error}: {x} {y}");
        }
    }
}

#[test]
fn what_cannot_be_reached_is_said() {
    let a = springs(300, 1e-4);
    let b = right(300);
    let run = |error, lives| outer(&a, &Rough::of(&a, error, lives), &b, 1e-10, &crate::never);
    assert_eq!(run(5.0, 1000).unwrap_err(), Declined::Slow);
    assert_eq!(run(1e-4, 2).unwrap_err(), Declined::Lost);
    let rough = Rough::of(&a, 1e-4, 1000);
    let stopped = outer(&a, &rough, &b, 1e-10, &|| true);
    assert_eq!(stopped.unwrap_err(), Declined::Stopped);
    let nothing = outer(&a, &rough, &[0.0; 300], 1e-10, &crate::never).unwrap();
    assert!(nothing.x.iter().all(|x| *x == 0.0));
}

/// The same list, told in words.
#[test]
fn the_list_says_where_and_why() {
    let solved = |card: Option<&str>, declined| Solved {
        unknowns: 600_000,
        card: card.map(str::to_owned),
        rounds: 40,
        seconds: 2.0,
        declined,
    };
    log::take();
    log::add([
        solved(Some("A"), None),
        solved(Some("A"), None),
        solved(None, Some(Declined::Lost)),
    ]);
    let told = log::told(&log::take());
    assert!(
        told[0].contains("2 times") && told[0].contains("(A) in 4.0 s"),
        "{told:?}"
    );
    assert!(
        told[1].contains("on the processor") && told[1].contains("lost"),
        "{told:?}"
    );
    assert!(log::take().is_empty());
}
