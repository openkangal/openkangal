// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers a factor is made of: real ones for matrices that are positive
//! definite, complex ones for matrices that are symmetric (not Hermitian) as
//! those of waves with losses are. In both cases the factor is `L Lᵀ` with the
//! plain transpose, so all loops are shared; only the square on the diagonal
//! is made differently. Design: `docs/design/simulation-core.md`, "Complex
//! symmetric matrices".

use crate::SolveError;
use faer::dyn_stack::{MemBuffer, MemStack};
use faer::linalg::cholesky::llt::factor::cholesky_in_place;
use faer::traits::ComplexField;
use faer::{c64, MatMut, Par};
use std::ops::{AddAssign, Neg, SubAssign};

pub(crate) trait Number:
    ComplexField + Copy + Default + AddAssign + SubAssign + Neg<Output = Self> + Send + Sync + 'static
{
    const ONE: Self;

    fn magnitude(self) -> f64;

    /// Factorises a small square in place; only its lower triangle is read.
    /// A pivot below `least` is replaced or refused.
    fn factor_top(
        top: MatMut<'_, Self>,
        least: f64,
        room: &mut MemBuffer,
    ) -> Result<(), SolveError>;
}

impl Number for f64 {
    const ONE: f64 = 1.0;

    fn magnitude(self) -> f64 {
        self.abs()
    }

    fn factor_top(
        top: MatMut<'_, f64>,
        _least: f64,
        room: &mut MemBuffer,
    ) -> Result<(), SolveError> {
        cholesky_in_place(
            top,
            Default::default(),
            Par::Seq,
            MemStack::new(room),
            Default::default(),
        )
        .map(|_| ())
        .map_err(|_| SolveError::NotPositiveDefinite)
    }
}

impl Number for c64 {
    const ONE: c64 = c64 { re: 1.0, im: 0.0 };

    fn magnitude(self) -> f64 {
        self.norm()
    }

    /// Without exchanges, which would cost the structure of the factor. What
    /// a pivot of nearly nothing spoils is put right by refining the solution
    /// (`complex.rs`).
    fn factor_top(
        mut top: MatMut<'_, c64>,
        least: f64,
        _room: &mut MemBuffer,
    ) -> Result<(), SolveError> {
        let n = top.nrows();
        // By columns, the diagonal first.
        let mut columns: Vec<Vec<c64>> = Vec::with_capacity(n);
        for j in 0..n {
            let mut own: Vec<c64> = (j..n).map(|i| top[(i, j)]).collect();
            for (k, before) in columns.iter().enumerate() {
                let tail = &before[j - k..];
                let by = tail[0];
                for (o, b) in own.iter_mut().zip(tail) {
                    *o -= *b * by;
                }
            }
            if !own[0].is_finite() {
                return Err(SolveError::NoConvergence(f64::INFINITY));
            }
            if own[0].norm() < least {
                own[0] = c64::new(least, 0.0);
            }
            let root = own[0].sqrt();
            let over = c64::ONE / root;
            own[0] = root;
            own[1..].iter_mut().for_each(|o| *o *= over);
            columns.push(own);
        }
        for (j, own) in columns.iter().enumerate() {
            for (i, v) in own.iter().enumerate() {
                top[(j + i, j)] = *v;
            }
        }
        Ok(())
    }
}
