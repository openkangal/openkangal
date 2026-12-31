// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers that hang on the time alone. Where they jump or bend, a step ends.

use crate::part::{Now, Part, Turned};
use crate::BlockError;
use std::f64::consts::TAU;

/// `before` until `at`, then `after`.
pub struct Step {
    pub at: f64,
    pub before: f64,
    pub after: f64,
}

impl Part for Step {
    fn outputs(&self) -> usize {
        1
    }

    fn memory(&self) -> Vec<f64> {
        vec![0.0]
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = match now.memory[0] > 0.0 {
            true => self.after,
            false => self.before,
        };
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let is_new = now.t >= self.at && now.memory[0] == 0.0;
        is_new.then(|| {
            to.memory[0] = 1.0;
            ""
        })
    }

    fn next(&self, t: f64, _memory: &[f64]) -> Option<f64> {
        Some(self.at).filter(|at| *at > t)
    }
}

/// `mean + size sin(2 pi hz t + phase)`, the phase in rad.
pub struct Sine {
    pub mean: f64,
    pub size: f64,
    pub hz: f64,
    pub phase: f64,
}

impl Part for Sine {
    fn outputs(&self) -> usize {
        1
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = self.mean + self.size * (TAU * self.hz * now.t + self.phase).sin();
    }

    /// Else a long step could pass whole swings over.
    fn longest(&self) -> Option<f64> {
        (self.hz.abs() > 0.0).then(|| 0.1 / self.hz.abs())
    }
}

/// Up and down again: `high` for a `share` of each `period`, from 0 on.
pub struct Pulses {
    low: f64,
    high: f64,
    period: f64,
    share: f64,
}

impl Pulses {
    pub fn new(low: f64, high: f64, period: f64, share: f64) -> Result<Pulses, BlockError> {
        if !(period > 0.0 && period.is_finite() && share > 0.0 && share < 1.0) {
            return BlockError::drawn("pulses need a period above 0 and a share between 0 and 1");
        }
        Ok(Pulses {
            low,
            high,
            period,
            share,
        })
    }

    /// The end of the part it is in at `t`, and whether that part is high.
    fn part_at(&self, t: f64) -> (f64, bool) {
        let n = super::beat(t, self.period);
        let down = (n + self.share) * self.period;
        match t < down - 1e-6 * self.period {
            true => (down, t >= 0.0),
            false => ((n + 1.0) * self.period, false),
        }
    }
}

impl Part for Pulses {
    fn outputs(&self) -> usize {
        1
    }

    fn memory(&self) -> Vec<f64> {
        vec![0.0]
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = match now.memory[0] > 0.0 {
            true => self.high,
            false => self.low,
        };
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let high = super::number(self.part_at(now.t).1);
        (high != now.memory[0]).then(|| {
            to.memory[0] = high;
            ""
        })
    }

    fn next(&self, t: f64, _memory: &[f64]) -> Option<f64> {
        Some(self.part_at(t).0)
    }
}

/// A table over time: straight between two rows, level before and behind; two
/// rows at one time are a jump.
pub struct Course {
    rows: Vec<[f64; 2]>,
}

impl Course {
    pub fn new(rows: Vec<[f64; 2]>) -> Result<Course, BlockError> {
        let rises = rows.windows(2).all(|w| w[0][0] <= w[1][0]);
        let is_good = !rows.is_empty() && rows.iter().flatten().all(|v| v.is_finite());
        match rises && is_good {
            true => Ok(Course { rows }),
            false => BlockError::drawn("a table over time needs rows by rising time"),
        }
    }
}

impl Part for Course {
    fn outputs(&self) -> usize {
        1
    }

    /// How many rows are behind it.
    fn memory(&self) -> Vec<f64> {
        vec![0.0]
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        let next = now.memory[0] as usize;
        let before = next.checked_sub(1).map(|i| self.rows[i]);
        out[0] = match (before, self.rows.get(next)) {
            (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * (now.t - a[0]) / (b[0] - a[0]),
            (Some(a), None) => a[1],
            (None, Some(b)) => b[1],
            (None, None) => 0.0,
        };
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let behind = self.rows.partition_point(|r| r[0] <= now.t) as f64;
        (behind != now.memory[0]).then(|| {
            to.memory[0] = behind;
            ""
        })
    }

    fn next(&self, t: f64, _memory: &[f64]) -> Option<f64> {
        let behind = self.rows.partition_point(|r| r[0] <= t);
        self.rows.get(behind).map(|r| r[0])
    }
}
