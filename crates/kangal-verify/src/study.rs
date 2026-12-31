// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs a problem at several element sizes and judges it.

use crate::order::{self, Observed};
use crate::{Method, Problem, Run, Status, VerifyError};

/// A problem computed at one or more sizes.
#[derive(Clone, Debug)]
pub struct Study {
    pub problem: Problem,
    /// Element size and what it gave, coarse to fine.
    pub runs: Vec<(f64, Run)>,
    /// From this run on the accepted errors hold.
    pub judged_from: usize,
}

/// How one check of a study came out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outcome {
    /// The value and the error at the finest size.
    pub value: f64,
    pub error: f64,
    /// Every judged run is within the accepted error.
    pub passed: bool,
    pub order: Option<Observed>,
}

/// Computes `problem` at its first `sizes` element sizes (all of them when
/// there are fewer).
pub fn study(problem: &Problem, sizes: usize) -> Result<Study, VerifyError> {
    let Method {
        sizes: all,
        judged_from,
        solve,
    } = match problem.status {
        Status::Solved(m) => m,
        Status::Open(needs) => return Err(VerifyError::Open(needs)),
    };
    let mut runs = Vec::new();
    for &size in all.iter().take(sizes) {
        let run = solve(size)?;
        if run.values.len() != problem.checks.len() {
            return Err(VerifyError::Values {
                expected: problem.checks.len(),
                got: run.values.len(),
            });
        }
        runs.push((size, run));
    }
    Ok(Study {
        problem: problem.clone(),
        runs,
        judged_from,
    })
}

impl Study {
    /// The outcome of each check, in their order. Nothing passes without a
    /// judged run.
    pub fn outcomes(&self) -> Vec<Outcome> {
        (self.problem.checks.iter().enumerate())
            .map(|(i, check)| {
                let values: Vec<(usize, f64)> = (self.runs.iter())
                    .map(|(_, r)| (r.elements, r.values[i]))
                    .collect();
                let errors: Vec<(usize, f64)> =
                    values.iter().map(|&(n, v)| (n, check.error(v))).collect();
                let judged = values.get(self.judged_from..).unwrap_or_default();
                Outcome {
                    value: values.last().map_or(f64::NAN, |v| v.1),
                    error: errors.last().map_or(f64::NAN, |e| e.1),
                    passed: !judged.is_empty() && judged.iter().all(|v| check.passes(v.1)),
                    order: if check.exact {
                        order::from_errors(&errors)
                    } else {
                        order::from_values(&values)
                    },
                }
            })
            .collect()
    }

    pub fn passed(&self) -> bool {
        self.outcomes().iter().all(|o| o.passed)
    }
}

#[cfg(test)]
#[path = "study_tests.rs"]
mod tests;
