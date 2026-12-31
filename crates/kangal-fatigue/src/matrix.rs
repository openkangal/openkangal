// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rainflow matrix: how many cycles of which range at which mean.

use crate::error::FatigueError;
use crate::rainflow::Cycle;

/// Counts by range and mean in equal steps.
#[derive(Clone, Debug, PartialEq)]
pub struct RainflowMatrix {
    /// The ends of the steps of the range, from zero; one more than steps.
    pub ranges: Vec<f64>,
    /// The ends of the steps of the mean.
    pub means: Vec<f64>,
    /// `counts[range][mean]`.
    pub counts: Vec<Vec<f64>>,
}

impl RainflowMatrix {
    /// Sorts `cycles` into `steps` by `steps` fields that just hold them all.
    pub fn of(cycles: &[Cycle], steps: usize) -> Result<RainflowMatrix, FatigueError> {
        if !(1..=256).contains(&steps) {
            return Err(FatigueError::BadInput("1 to 256 steps of the matrix"));
        }
        let widest = cycles
            .iter()
            .map(Cycle::range)
            .fold(0.0, kangal_field::larger);
        let means = cycles.iter().map(Cycle::mean);
        let lowest = means.clone().fold(f64::INFINITY, f64::min);
        let highest = means.fold(f64::NEG_INFINITY, f64::max);
        let (lowest, highest) = if lowest < highest {
            (lowest, highest)
        } else {
            // One mean only, or none: a field around it.
            let middle = if lowest.is_finite() { lowest } else { 0.0 };
            let half = if widest > 0.0 { 0.5 * widest } else { 0.5 };
            (middle - half, middle + half)
        };
        let widest = if widest > 0.0 { widest } else { 1.0 };
        let ends = |lo: f64, hi: f64| -> Vec<f64> {
            (0..=steps)
                .map(|i| lo + (hi - lo) * i as f64 / steps as f64)
                .collect()
        };
        let field = |x: f64, lo: f64, hi: f64| {
            (((x - lo) / (hi - lo) * steps as f64) as usize).min(steps - 1)
        };
        let mut counts = vec![vec![0.0; steps]; steps];
        for c in cycles {
            counts[field(c.range(), 0.0, widest)][field(c.mean(), lowest, highest)] += c.count;
        }
        Ok(RainflowMatrix {
            ranges: ends(0.0, widest),
            means: ends(lowest, highest),
            counts,
        })
    }
}
