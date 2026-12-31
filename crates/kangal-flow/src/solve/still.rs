// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rounds until the turbulence stands as still as the flow. A round of a flow judges mass and
//! forces only: enough for the flow, but not for an adjoint, which takes every equation as
//! settled.

use super::rounds::Solver;
use crate::{FlowError, Watch};

impl Solver<'_> {
    /// Goes on with a settled flow until a round changes `k` and `omega` by less than the
    /// tolerance, as a mean of the parts of the cells. False: they do not come to rest.
    pub(crate) fn stand_still(&mut self, watch: &mut Watch) -> Result<bool, FlowError> {
        let within = self.options.tolerance;
        let Some(mut before) = self.stirs_with() else {
            return Ok(true);
        };
        for _ in 0..self.options.rounds {
            let mut now = self.round(None)?;
            now.round = self.rounds.len() + 1;
            let flows = now.worst();
            self.report(now, watch)?;
            let new = self.stirs_with().unwrap_or_default();
            let moved = before.iter().zip(&new).map(|(old, new)| change(old, new));
            let moved = moved.fold(0.0, kangal_field::larger);
            before = new;
            if moved < within && flows < within {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Goes on with the heat alone until it rests; `false`: it does not.
    pub(crate) fn warm_again(&mut self, watch: &mut Watch) -> Result<bool, FlowError> {
        const ROUNDS: usize = 400;
        for _ in 0..ROUNDS {
            if (watch.stopped)() {
                return Err(FlowError::Stopped);
            }
            if self.warm(None) < 0.1 * self.options.tolerance {
                return Ok(true);
            }
        }
        // As good as asked for is enough.
        Ok(self.warm(None) < self.options.tolerance)
    }

    fn stirs_with(&self) -> Option<[Vec<f64>; 2]> {
        self.stirred.as_ref().map(|t| t.model.two())
    }
}

/// The mean change against the larger of the value and a thousandth of the mean.
fn change(old: &[f64], new: &[f64]) -> f64 {
    let count = new.len().max(1) as f64;
    let least = 1e-3 * new.iter().sum::<f64>() / count + f64::MIN_POSITIVE;
    let parts = old.iter().zip(new);
    parts
        .map(|(o, n)| (n - o).abs() / n.max(least))
        .sum::<f64>()
        / count
}
