// SPDX-License-Identifier: AGPL-3.0-or-later
//! Large sparse systems with one unknown per cell.

use crate::parallel;

mod dense;
mod elsewhere;
mod matrix;
mod multigrid;
mod solver;

pub(crate) use elsewhere::Elsewhere;
pub(crate) use matrix::{Matrix, Pattern};
pub(crate) use multigrid::Multigrid;
pub(crate) use solver::{gcr, sweep, Goal};

/// Operations for one row of a matrix.
const ROW: usize = 20;

fn dot(a: &[f64], b: &[f64]) -> f64 {
    parallel::sum(a.len(), 2, |i| a[i] * b[i])
}

/// `a + f b`
fn add(a: &mut [f64], f: f64, b: &[f64]) {
    parallel::pieces(a, 4096, 2, |first, a| {
        a.iter_mut().zip(&b[first..]).for_each(|(a, b)| *a += f * b);
    });
}

#[cfg(test)]
#[path = "../linear_tests.rs"]
mod tests;
