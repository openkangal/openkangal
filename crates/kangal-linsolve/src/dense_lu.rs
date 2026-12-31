// SPDX-License-Identifier: AGPL-3.0-or-later
//! Full complex matrices without any symmetry, as those of boundary
//! integrals: `P A = L U` with exchange of rows, in panels with parallel
//! products. Design: `docs/design/simulation-core.md`, "Full matrices".

use crate::dense::Poll;
use crate::parallel::{self, Threads};
use crate::SolveError;
use faer::linalg::triangular_solve::{
    solve_lower_triangular_in_place, solve_unit_lower_triangular_in_place,
    solve_unit_upper_triangular_in_place, solve_upper_triangular_in_place,
};
use faer::prelude::ReborrowMut;
use faer::{c64, Accum, MatMut, MatRef, Par};

/// Columns treated at once. The panel itself is worked on one thread.
const PANEL: usize = 48;

pub struct DenseLu {
    size: usize,
    /// By columns: `L` below the diagonal, whose own is one, and `U`.
    values: Vec<c64>,
    /// Row `k` was exchanged with this one, in this order.
    exchanged: Vec<usize>,
}

impl DenseLu {
    /// Factorises `a` of `size` rows, stored by columns.
    pub fn factor(
        a: Vec<c64>,
        size: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<DenseLu, SolveError> {
        DenseLu::factor_above(a, size, 0.0, stopped)
    }

    /// The same where a pivot below `least` is replaced by it: what that
    /// spoils has to be put right by refining. 0: such a matrix is refused.
    pub(crate) fn factor_above(
        mut a: Vec<c64>,
        size: usize,
        least: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<DenseLu, SolveError> {
        if a.len() != size * size {
            return Err(SolveError::Shape);
        }
        let mut poll = Poll::new(stopped);
        let mut exchanged = Vec::with_capacity(size);
        for p in (0..size).step_by(PANEL) {
            let w = (size - p).min(PANEL);
            let (left, rest) = a.split_at_mut(p * size);
            let (panel, right) = rest.split_at_mut(w * size);
            factor_panel(panel, size, p, least, &mut exchanged)?;
            for column in left.chunks_mut(size).chain(right.chunks_mut(size)) {
                for (k, with) in exchanged.iter().enumerate().skip(p) {
                    column.swap(k, *with);
                }
            }
            let after = right.len() / size;
            if after == 0 {
                continue;
            }
            poll.spend((size - p) * w * after)?;
            let panel = MatRef::from_column_major_slice(&*panel, size, w);
            let right = MatMut::from_column_major_slice_mut(right, size, after);
            let (_, right) = right.split_at_row_mut(p);
            let (mut top, below) = right.split_at_row_mut(w);
            let own = panel.subrows(p, w);
            solve_unit_lower_triangular_in_place(own, top.rb_mut(), Par::Seq);
            parallel::product(
                Threads::All,
                below,
                Accum::Add,
                panel.subrows(p + w, size - p - w),
                top.as_ref(),
                -c64::ONE,
            );
        }
        Ok(DenseLu {
            size,
            values: a,
            exchanged,
        })
    }

    /// Solves `A x = b` in place; `x` holds one right side after the other.
    pub fn solve(&self, x: &mut [c64]) -> Result<(), SolveError> {
        if self.size == 0 || x.len() % self.size != 0 {
            return Err(SolveError::Shape);
        }
        self.solve_lower(x);
        self.solve_upper(x);
        Ok(())
    }

    fn factors(&self) -> MatRef<'_, c64> {
        MatRef::from_column_major_slice(&self.values, self.size, self.size)
    }

    fn sides<'x>(&self, x: &'x mut [c64]) -> MatMut<'x, c64> {
        let sides = x.len() / self.size;
        MatMut::from_column_major_slice_mut(x, self.size, sides)
    }

    /// `L⁻¹ P x`, in place.
    pub(crate) fn solve_lower(&self, x: &mut [c64]) {
        for column in x.chunks_mut(self.size) {
            for (k, with) in self.exchanged.iter().enumerate() {
                column.swap(k, *with);
            }
        }
        solve_unit_lower_triangular_in_place(self.factors(), self.sides(x), Par::Seq);
    }

    /// `U⁻¹ x`.
    pub(crate) fn solve_upper(&self, x: &mut [c64]) {
        solve_upper_triangular_in_place(self.factors(), self.sides(x), Par::Seq);
    }

    /// `U⁻ᵀ x`, with the plain transpose.
    pub(crate) fn solve_upper_transposed(&self, x: &mut [c64]) {
        solve_lower_triangular_in_place(self.factors().transpose(), self.sides(x), Par::Seq);
    }

    /// `Pᵀ L⁻ᵀ x`.
    pub(crate) fn solve_lower_transposed(&self, x: &mut [c64]) {
        let turned = self.factors().transpose();
        solve_unit_upper_triangular_in_place(turned, self.sides(x), Par::Seq);
        for column in x.chunks_mut(self.size) {
            for (k, with) in self.exchanged.iter().enumerate().rev() {
                column.swap(k, *with);
            }
        }
    }
}

/// Factorises the columns of a panel from row `first` on.
fn factor_panel(
    panel: &mut [c64],
    size: usize,
    first: usize,
    least: f64,
    exchanged: &mut Vec<usize>,
) -> Result<(), SolveError> {
    let width = panel.len() / size;
    for j in 0..width {
        let (done, rest) = panel.split_at_mut(j * size);
        let own = &mut rest[..size];
        for (c, before) in done.chunks(size).enumerate() {
            let at = first + c;
            let by = own[at];
            for (o, l) in own[at + 1..].iter_mut().zip(&before[at + 1..]) {
                *o -= *l * by;
            }
        }
        let k = first + j;
        let sizes = own[k..].iter().map(|v| v.norm_sqr());
        let largest = sizes.enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
        let (at, square) = largest.map_or((k, 0.0), |(i, s)| (k + i, s));
        if !(square > 0.0 || least > 0.0) || !square.is_finite() {
            return Err(SolveError::BadDiagonal);
        }
        exchanged.push(at);
        for column in panel.chunks_mut(size) {
            column.swap(k, at);
        }
        let own = &mut panel[j * size..][..size];
        if own[k].norm() < least {
            own[k] = c64::new(least, 0.0);
        }
        let over = c64::ONE / own[k];
        own[k + 1..].iter_mut().for_each(|v| *v *= over);
    }
    Ok(())
}

#[cfg(test)]
#[path = "dense_lu_tests.rs"]
mod tests;
