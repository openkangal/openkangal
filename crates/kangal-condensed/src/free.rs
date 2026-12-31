// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part with nothing held: how it strains under forces that move it as a
//! whole too, and what these leave.
//!
//! With the motions as a rigid body `R` (of mass 1) and `A = 1 - M R R'` the
//! answer is `A' H A f`, `H` that of the part held so that it just cannot
//! float. A balanced force needs no holding, so where it is held does not
//! matter.

use crate::held::{beside, Held};
use crate::part::{add, dot, times};
use crate::{CondenseError, Part};
use kangal_linsolve::{Pencil, SolveError};

pub(crate) struct Free<'a> {
    held: Held<'a>,
    /// `R`, and `M R`.
    pub rigid: Vec<Vec<f64>>,
    felt: Vec<Vec<f64>>,
}

/// As many rows of `rows` as there are motions, those that hold them best.
fn holding(rows: &[Vec<f64>], motions: usize) -> Option<Vec<usize>> {
    /// A motion held by less than this part of a row is not held.
    const HELD: f64 = 1e-6;
    let own: Vec<f64> = rows.iter().map(|r| dot(r, r)).collect();
    let mut left = rows.to_vec();
    let mut out: Vec<usize> = Vec::with_capacity(motions);
    while out.len() < motions {
        let parts = left.iter().zip(&own).enumerate();
        let parts = parts.filter(|(_, (_, own))| **own > 0.0);
        let parts = parts.map(|(i, (r, own))| (i, dot(r, r) / own));
        let (i, part) = parts.max_by(|a, b| a.1.total_cmp(&b.1))?;
        if part <= HELD * HELD {
            return None;
        }
        let length = dot(&left[i], &left[i]).sqrt();
        let way: Vec<f64> = left[i].iter().map(|v| v / length).collect();
        for r in &mut left {
            let by = dot(r, &way);
            add(r, -by, &way);
        }
        out.push(i);
    }
    out.sort_unstable();
    Some(out)
}

impl<'a> Free<'a> {
    /// `rigid`: the motions of the part as a whole, which strain nothing.
    pub fn new(
        part: &'a Part,
        rigid: &[Vec<f64>],
        memory: usize,
        stopped: &'a dyn Fn() -> bool,
    ) -> Result<Free<'a>, CondenseError> {
        /// A force this small beside the stiffness is none.
        const NONE: f64 = 1e-6;
        if rigid.iter().any(|r| r.len() != part.size()) {
            return Err(CondenseError::BadInput("the motions as a whole"));
        }
        let stiff = part.stiffness.diagonal();
        for r in rigid {
            let force = times(&part.stiffness, r);
            let own: f64 = r.iter().zip(&stiff).map(|(r, k)| (r * k).powi(2)).sum();
            if dot(&force, &force) > NONE * NONE * own {
                return Err(CondenseError::BadInput(
                    "a stiffness that holds the part against a motion as a whole",
                ));
            }
        }
        let rigid = beside(part, &[], rigid.to_vec());
        // How much each kept number moves with each of them.
        let columns: Vec<Vec<f64>> = rigid.iter().map(|r| times(&part.kept, r)).collect();
        let row = |r: usize| columns.iter().map(|c| c[r]).collect();
        let rows: Vec<Vec<f64>> = (0..part.kept.nrows).map(row).collect();
        let which = holding(&rows, rigid.len()).ok_or(CondenseError::Loose)?;
        Ok(Free {
            held: Held::new(part, &which, memory, stopped)?,
            felt: rigid.iter().map(|r| times(&part.mass, r)).collect(),
            rigid,
        })
    }

    /// `force` without what moves the part as a whole.
    pub fn balanced(&self, force: &[f64]) -> Vec<f64> {
        let mut out = force.to_vec();
        for (r, felt) in self.rigid.iter().zip(&self.felt) {
            add(&mut out, -dot(r, force), felt);
        }
        out
    }
}

impl Pencil for Free<'_> {
    fn size(&self) -> usize {
        self.held.part.size()
    }

    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        Ok(self.solve_all(&[b.to_vec()])?.swap_remove(0))
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        let forces: Vec<Vec<f64>> = b.iter().map(|b| self.balanced(b)).collect();
        let mut out = self.held.solve_all(&forces)?;
        for x in &mut out {
            for (r, felt) in self.rigid.iter().zip(&self.felt) {
                let by = dot(felt, x);
                add(x, -by, r);
            }
        }
        Ok(out)
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        self.held.part.mass.matvec(x, y);
    }
}
