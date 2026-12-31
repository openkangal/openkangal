// SPDX-License-Identifier: AGPL-3.0-or-later
//! Follows a few quantities in time when some of them settle a million times faster
//! than others: the second method of Rosenbrock type of J. G. Verwer and others, "A
//! second-order Rosenbrock method applied to photochemical dispersion problems", SIAM
//! Journal on Scientific Computing 20, 1999. Its steps follow the error.

use crate::solve::{is_turned, solve};
use crate::BurnError;

/// 1 + 1/√2: rates that settle at once are damped wholly.
const GAMMA: f64 = 1.707_106_781_186_547_5;
const MOST_STEPS: usize = 200_000;
/// What grows by itself may grow by `exp(1 / 16)` in a step, no more.
const GROWS: f64 = 16.0;

pub(crate) struct Course<'a> {
    /// Change of each quantity in a second.
    pub change: &'a dyn Fn(&[f64]) -> Vec<f64>,
    /// How the changes follow each quantity, by that quantity, from the quantities and
    /// their changes; `None`: found by moving each a little.
    pub slopes: Option<&'a Slopes<'a>>,
    /// What counts as nothing, for all quantities.
    pub small: f64,
    /// The error of a step over the quantity.
    pub error: f64,
}

pub(crate) type Slopes<'a> = dyn Fn(&[f64], &[f64]) -> Vec<Vec<f64>> + 'a;

/// What to do after a step.
pub(crate) enum After {
    Go,
    Stop,
}

impl Course<'_> {
    /// From `start` for `time` s; `see` gets the time and the quantities after every
    /// step.
    pub fn follow(
        &self,
        start: &[f64],
        time: f64,
        see: &mut dyn FnMut(f64, &[f64]) -> After,
    ) -> Result<Vec<f64>, BurnError> {
        let (mut now, mut at) = (start.to_vec(), 0.0);
        let mut step = 1e-9 * time;
        for _ in 0..MOST_STEPS {
            if at >= time * (1.0 - 1e-12) {
                return Ok(now);
            }
            step = step.min(time - at);
            let Some((next, off)) = self.step(&now, step) else {
                step *= 0.25;
                continue;
            };
            let grows = 0.8 / off.max(1e-8).sqrt();
            if off <= 1.0 {
                at += step;
                now = next;
                if let After::Stop = see(at, &now) {
                    return Ok(now);
                }
            }
            step *= grows.clamp(0.2, 4.0);
            if step < 1e-16 * time {
                break;
            }
        }
        Err(BurnError::NotSettled)
    }

    /// Would something that grows by itself be stepped over? A method that damps all that
    /// settles damps this too when the step is longer than its growth takes: the seeds of a
    /// fire, far below what counts, would go out. A factor of the equations then turns its
    /// sign. Only with slopes that are exact, for others turn it by their own errors.
    fn steps_over(&self, turns: &[Vec<f64>], step: f64) -> bool {
        let n = turns.len();
        let own = |i: usize, j: usize| f64::from(i == j) - GROWS * step * turns[j][i];
        self.slopes.is_some()
            && is_turned(
                (0..n)
                    .map(|i| (0..n).map(|j| own(i, j)).collect())
                    .collect(),
            )
    }

    /// The quantities after `step`, and the error over that allowed; `None`: it is too long.
    fn step(&self, now: &[f64], step: f64) -> Option<(Vec<f64>, f64)> {
        let n = now.len();
        let first = (self.change)(now);
        let turns = match self.slopes {
            Some(own) => own(now, &first),
            None => self.found_slopes(now, &first),
        };
        if self.steps_over(&turns, step) {
            return None;
        }
        let solve_for = |right: &[f64]| {
            let row = |i: usize| -> Vec<f64> {
                let own = |j: usize| f64::from(i == j) - GAMMA * step * turns[j][i];
                (0..n).map(own).chain([right[i]]).collect()
            };
            solve((0..n).map(row).collect())
        };
        let k1 = solve_for(&first)?;
        let there: Vec<f64> = now.iter().zip(&k1).map(|(y, k)| y + step * k).collect();
        let second = (self.change)(&there);
        let right: Vec<f64> = second.iter().zip(&k1).map(|(f, k)| f - 2.0 * k).collect();
        let k2 = solve_for(&right)?;
        let (mut next, mut off) = (Vec::with_capacity(n), 0.0f64);
        for i in 0..n {
            let y = now[i] + step * (1.5 * k1[i] + 0.5 * k2[i]);
            let apart = 0.5 * step * (k1[i] + k2[i]);
            let allowed = self.error * y.abs().max(now[i].abs()) + self.small;
            off = kangal_field::larger(off, apart.abs() / allowed);
            next.push(y);
        }
        off.is_finite().then_some((next, off))
    }

    /// How the changes follow each quantity.
    fn found_slopes(&self, now: &[f64], first: &[f64]) -> Vec<Vec<f64>> {
        (0..now.len())
            .map(|j| {
                let by = (1e-6 * now[j].abs()).max(1e-3 * self.small);
                let mut beside = now.to_vec();
                beside[j] += by;
                let other = (self.change)(&beside);
                other.iter().zip(first).map(|(a, b)| (a - b) / by).collect()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One quantity runs at a million a second to the other, which dies away in 1 s.
    #[test]
    fn fast_and_slow_ones_go_together() {
        let change = |y: &[f64]| vec![-1e6 * (y[0] - y[1]), -y[1]];
        let course = Course {
            change: &change,
            slopes: None,
            small: 1e-9,
            error: 1e-5,
        };
        let mut steps = 0;
        let end = course
            .follow(&[0.0, 1.0], 2.0, &mut |_, _| {
                steps += 1;
                After::Go
            })
            .unwrap();
        let known = (-2.0f64).exp();
        assert!((end[1] - known).abs() < 1e-4, "{end:?}");
        assert!((end[0] - known).abs() < 1e-4, "{end:?}");
        assert!(steps < 5000, "{steps}");
    }

    /// `y' = k y (1 - y)` from a seed far below what counts: half of it is there after
    /// `ln(1 / seed) / k`, and a time a thousand times as long does not miss it.
    #[test]
    fn a_seed_is_not_stepped_over() {
        let k = 1e5;
        let change = |y: &[f64]| vec![k * y[0] * (1.0 - y[0])];
        let slopes = |y: &[f64], _: &[f64]| vec![vec![k * (1.0 - 2.0 * y[0])]];
        let course = Course {
            change: &change,
            slopes: Some(&slopes),
            small: 1e-9,
            error: 1e-4,
        };
        let seed = 1e-14f64;
        let mut half = None;
        let end = course
            .follow(&[seed], 0.3, &mut |at, y| {
                half = half.or((y[0] > 0.5).then_some(at));
                After::Go
            })
            .unwrap();
        assert!((end[0] - 1.0).abs() < 1e-6, "{end:?}");
        let known = -seed.ln() / k;
        assert!((half.unwrap() / known - 1.0).abs() < 0.01, "{half:?}");
    }
}
