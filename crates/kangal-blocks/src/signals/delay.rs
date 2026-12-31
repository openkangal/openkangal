// SPDX-License-Identifier: AGPL-3.0-or-later
//! The input as it was a while ago. Its jumps come through as jumps.

use crate::part::{Now, Part, Turned};
use crate::BlockError;
use std::collections::VecDeque;

/// Steps within the while, so that straight pieces are near enough.
const PIECES: f64 = 50.0;

pub struct Delay {
    by: f64,
    before: f64,
    /// Times at which they come out, and values; one time twice is a jump.
    kept: VecDeque<[f64; 2]>,
}

impl Delay {
    /// `before` is what it gives until the first value has come through.
    pub fn new(by: f64, before: f64) -> Result<Delay, BlockError> {
        match by > 0.0 && by.is_finite() {
            true => Ok(Delay {
                by,
                before,
                kept: VecDeque::new(),
            }),
            false => BlockError::drawn("a delay takes longer than 0"),
        }
    }
}

impl Part for Delay {
    fn late(&self) -> Option<f64> {
        Some(self.by)
    }

    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    /// The last moment at which something happened: a jump at a later one is
    /// still to come.
    fn memory(&self) -> Vec<f64> {
        vec![f64::NEG_INFINITY]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        let (t, last) = (now.t, now.memory[0]);
        let next = self.kept.partition_point(|p| p[0] < t || p[0] <= last);
        let before = next.checked_sub(1).and_then(|i| self.kept.get(i));
        out[0] = match (before, self.kept.get(next)) {
            (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0]),
            (Some(a), None) => a[1],
            (None, _) => self.before,
        };
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        (now.t > now.memory[0]).then(|| {
            to.memory[0] = now.t;
            ""
        })
    }

    fn next(&self, t: f64, _memory: &[f64]) -> Option<f64> {
        // The first value comes out as a jump too.
        let first = self.kept.front().map(|p| p[0]).filter(|f| *f > t);
        let pairs = self.kept.iter().zip(self.kept.iter().skip(1));
        let mut jumps = pairs.filter(|(a, b)| a[0] == b[0]).map(|(a, _)| a[0]);
        first.or_else(|| jumps.find(|j| *j > t))
    }

    fn longest(&self) -> Option<f64> {
        Some(self.by / PIECES)
    }

    fn pass(&mut self, now: &Now, _settled: bool) -> Result<(), String> {
        let own = [now.t + self.by, now.inputs[0]];
        if self.kept.back() != Some(&own) {
            self.kept.push_back(own);
        }
        // Both sides of the last one that came out stay.
        while self.kept.get(2).is_some_and(|p| p[0] < now.t) {
            self.kept.pop_front();
        }
        Ok(())
    }
}
