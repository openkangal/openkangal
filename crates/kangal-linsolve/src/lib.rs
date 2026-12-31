// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sparse linear algebra for the simulation engines.
//!
//! * [`Coo`] collects `(row, col, value)` triplets (duplicates are summed) and
//!   converts to [`Csr`]; [`BlockCsr`] holds a matrix of 3 x 3 blocks, one per
//!   pair of nodes.
//! * [`Cholesky`] is a direct sparse factorisation for symmetric positive
//!   definite matrices; the structure and the dense kernels are those of
//!   `faer` (MIT). [`Analysis`] tells its size before it is made.
//!   [`DenseCholesky`] is the same for full matrices.
//! * [`Analysis::factor_complex`] is the same for complex symmetric matrices
//!   ([`ComplexCsr`]), which need not be definite; [`Analysis::factor_general`]
//!   for complex ones without symmetry.
//! * [`pcg`] and [`pcg_with`] are conjugate gradients, with the diagonal or a
//!   preconditioner of the caller; [`TwoLevel`] is the one for finite
//!   elements with mid-side nodes.
//! * [`place`] lets another place, such as a graphics card, do the most of an
//!   iterative solution.
//! * [`quadratic`] has equations of motion with damping, with or without
//!   symmetry: the motions that die out or grow, and the answer to swings.
//! * [`largest_pairs`] is a Lanczos method for the lowest modes of vibration.
//!
//! Long operations take a `stopped` function and return
//! [`SolveError::Stopped`] soon after it says `true`. Large
//! factors use several threads; a program for the web has one.
//! Design: `docs/design/simulation-core.md`.

mod blocks;
mod cholesky;
mod complex;
mod complex_general;
mod complex_iterate;
mod dense;
mod dense_lu;
mod lanczos;
pub mod made;
mod number;
mod ordering;
mod parallel;
mod pcg;
pub mod place;
pub mod quadratic;
mod rounding;
mod schur;
mod sparse;
mod supernodal;
mod two_level;

pub use blocks::{Block, BlockCsr};
pub use cholesky::{Analysis, Cholesky, Response};
pub use complex::{ComplexCsr, ComplexFactor};
pub use complex_general::GeneralFactor;
pub use complex_iterate::{cocg, ComplexPreconditioner};
pub use dense::{dense_product, DenseCholesky};
pub use dense_lu::DenseLu;
pub use faer::c64;
pub use kangal_limits::limit_threads;
pub use lanczos::{largest_pairs, orthonormal, Pair, Pencil};
pub use parallel::in_parallel;
pub use pcg::{pcg, pcg_until, pcg_with, IterResult, Operator, Preconditioner};
pub use sparse::{Coo, Csr};
pub use two_level::{Prolongation, TwoLevel};

/// Errors of the solvers.
#[derive(Clone, Debug, PartialEq)]
pub enum SolveError {
    /// The matrix is not square or the right-hand side has the wrong length.
    Shape,
    /// The factorisation found a non-positive pivot: the matrix is not SPD
    /// (for structures, usually missing restraints).
    NotPositiveDefinite,
    /// A diagonal entry (or block) is not positive, so it cannot be used as a
    /// preconditioner.
    BadDiagonal,
    /// The iteration did not converge; carries what was left, relative to the
    /// right-hand side (to the eigenvalue for modes).
    NoConvergence(f64),
    /// The factor would need this many bytes, more than allowed or available.
    TooLarge(usize),
    /// `stopped` said so.
    Stopped,
}

impl std::fmt::Display for SolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SolveError::Shape => write!(f, "the matrix and the load do not belong together"),
            SolveError::NotPositiveDefinite | SolveError::BadDiagonal => {
                write!(f, "they have no single solution; something may not be held")
            }
            SolveError::NoConvergence(left) => {
                write!(
                    f,
                    "the iteration did not settle, an error of {left:.1e} is left"
                )
            }
            SolveError::TooLarge(_) => write!(f, "they need too much memory; use larger elements"),
            SolveError::Stopped => write!(f, "stopped"),
        }
    }
}

/// The `stopped` function of a run that nobody stops.
pub fn never() -> bool {
    false
}

pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[cfg(test)]
mod complex_tests;
#[cfg(test)]
mod solve_tests;
#[cfg(test)]
mod two_level_tests;
