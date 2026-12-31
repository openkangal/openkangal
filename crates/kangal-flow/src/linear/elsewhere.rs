// SPDX-License-Identifier: AGPL-3.0-or-later
//! The same system round after round on another place than the processor, such
//! as a graphics card, with other numbers each time. What was prepared for
//! the numbers of one round serves the next ones too, as long as it brings
//! them to their goal in about as many steps. Design: `docs/design/card.md`,
//! "Pressure of flows".

use super::{Goal, Matrix};
use kangal_linsolve::place::{on_card, Kept, System};
use kangal_linsolve::{never, Csr, IterResult};

#[derive(Default)]
pub(crate) struct Elsewhere {
    /// The matrix in the shape the other place takes.
    matrix: Option<Csr>,
    kept: Option<Kept>,
    /// The steps the first solution took after the preparation.
    first: Option<usize>,
    /// The other place is not to be had, or did not do it: `kept` knows why.
    no: bool,
}

impl Elsewhere {
    /// The solution of `m x = b` with a remainder within `goal`, from the
    /// other place where that is wanted and does it, else from `here`.
    /// `held`: some of the numbers are tied to a given one; else only their
    /// differences are known.
    pub fn solve(
        &mut self,
        m: &Matrix,
        b: &[f64],
        goal: Goal,
        held: bool,
        here: impl FnOnce() -> Vec<f64>,
    ) -> Vec<f64> {
        if !Kept::wanted(b.len()) {
            return here();
        }
        if !self.no {
            if let Some(there) = self.there(m, b, goal, held) {
                return there;
            }
            self.no = true;
        }
        // The remarks tell why it was solved here.
        let mut out = Vec::new();
        let solved = || {
            out = here();
            Ok(IterResult {
                x: Vec::new(),
                iterations: 0,
                relative_residual: 0.0,
            })
        };
        let (kept, matrix) = (self.kept.get_or_insert_default(), &self.matrix);
        if let Some(matrix) = matrix {
            // Nothing here stops or fails.
            let _ = on_card(kept, matrix, b, goal.part, &never, solved);
        }
        out
    }

    fn there(&mut self, m: &Matrix, b: &[f64], goal: Goal, held: bool) -> Option<Vec<f64>> {
        self.take(m, held);
        let matrix = self.matrix.as_ref()?;
        let system = System::Cells(matrix);
        let current = self.first.is_some() && self.kept.as_ref().is_some_and(|k| k.renew(&system));
        if !current {
            // The old one leaves the card before the new one goes there.
            self.kept = None;
            self.first = None;
            self.kept = Kept::of(&system, &never).ok();
        }
        let found = (self.kept.as_mut()?)
            .solve(matrix, b, goal.part, &never)
            .ok()??;
        let first = *self.first.get_or_insert(found.iterations);
        if found.iterations > first + first / 2 + 4 {
            // Prepared anew the next time.
            self.first = None;
        }
        Some(found.x)
    }

    fn take(&mut self, m: &Matrix, held: bool) {
        let p = &m.pattern;
        let own = self.matrix.get_or_insert_with(|| Csr {
            nrows: p.rows(),
            ncols: p.rows(),
            indptr: p.start.iter().map(|s| *s as usize).collect(),
            indices: p.cols.clone(),
            vals: Vec::new(),
        });
        own.vals.clone_from(&m.values);
        if !held {
            // Any one cell may keep its value: the others follow it.
            own.vals[p.diag[0] as usize] *= 2.0;
        }
    }
}
