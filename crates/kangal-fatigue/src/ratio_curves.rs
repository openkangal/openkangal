// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mean stress by S-N curves at several stress ratios: in the Haigh diagram
//! the points of one life on the curves are joined by straight lines
//! (docs/design/fatigue.md, "Mean stress").

use crate::error::FatigueError;
use crate::line::Line;

/// Lines by rising mean over amplitude.
#[derive(Clone, Debug)]
pub(crate) struct RatioCurves(Vec<(f64, Line)>);

/// The lives searched, as logarithms: far beyond any curve on both sides.
const SEARCHED: (f64, f64) = (-20.0, 42.0);

impl RatioCurves {
    /// `lines` with the mean over the amplitude of their tests.
    pub fn new(mut lines: Vec<(f64, Line)>) -> Result<RatioCurves, FatigueError> {
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        if lines.len() < 2 || lines.windows(2).any(|w| w[1].0 - w[0].0 < 1e-9) {
            return Err(FatigueError::BadInput(
                "S-N curves at two or more different stress ratios",
            ));
        }
        Ok(RatioCurves(lines))
    }

    /// The amplitude that fails after `cycles` when the mean is `slope` times
    /// the amplitude. With more compression than on the first curve it is
    /// that of the first curve; past the last one the last line goes on.
    pub fn amplitude(&self, cycles: f64, slope: f64) -> f64 {
        let at = |i: usize| {
            let a = self.0[i].1.amplitude(cycles);
            (self.0[i].0 * a, a)
        };
        if slope <= self.0[0].0 {
            return at(0).1;
        }
        let last = self.0.len() - 1;
        let i = (1..last).find(|&i| slope <= self.0[i].0).unwrap_or(last);
        let ((m0, a0), (m1, a1)) = (at(i - 1), at(i));
        if slope > self.0[last].0 && a1 >= a0 {
            return a1;
        }
        // Where the ray `mean = slope * amplitude` meets the line of the two.
        let t = (slope * a0 - m0) / ((m1 - m0) - slope * (a1 - a0));
        a0 + t * (a1 - a0)
    }

    /// Cycles to failure of a cycle; infinite below the limits.
    pub fn cycles(&self, amplitude: f64, mean: f64) -> f64 {
        let slope = mean / amplitude;
        let holds = |n: f64| self.amplitude(n.exp(), slope) > amplitude * (1.0 + 1e-12);
        let (mut low, mut high) = SEARCHED;
        if holds(high) {
            return f64::INFINITY;
        }
        for _ in 0..60 {
            let middle = 0.5 * (low + high);
            if holds(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        high.exp()
    }

    /// The fewest cycles that all curves tell from tests.
    pub fn first(&self) -> f64 {
        (self.0.iter())
            .map(|(_, line)| line.first())
            .fold(0.0, kangal_field::larger)
    }
}
