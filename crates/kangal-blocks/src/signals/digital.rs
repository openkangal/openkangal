// SPDX-License-Identifier: AGPL-3.0-or-later
//! Counters, a store of one bit, and numbers of a few bits. A signal is on
//! above 0.5. At an event all of them read what was before it.

use super::{beat, next_beat, number};
use crate::part::{Now, Part, Turned};
use crate::BlockError;

const HALF: f64 = 0.5;

/// Counts how often its input comes on; after the last number 0 follows.
pub struct Counter {
    numbers: f64,
}

impl Counter {
    pub fn new(bits: f64) -> Result<Counter, BlockError> {
        match (1.0..=32.0).contains(&bits) && bits.fract() == 0.0 {
            true => Ok(Counter {
                numbers: bits.exp2(),
            }),
            false => BlockError::drawn("a counter has 1 to 32 bits"),
        }
    }
}

impl Part for Counter {
    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    /// Was the input on, and the count.
    fn memory(&self) -> Vec<f64> {
        vec![0.0, 0.0]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.memory[1];
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        let over = now.inputs[0] - HALF;
        out.push(if now.memory[0] > HALF { over } else { -over });
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let (is, was) = (now.inputs[0] > HALF, now.memory[0] > HALF);
        (is != was).then(|| {
            to.memory[0] = number(is);
            if is {
                to.memory[1] = (now.memory[1] + 1.0) % self.numbers;
            }
            ""
        })
    }

    fn jumps(&self) -> bool {
        true
    }
}

/// Comes on with its first input and goes off with its second, which counts
/// more.
pub struct Latch;

impl Part for Latch {
    fn inputs(&self) -> usize {
        2
    }

    fn outputs(&self) -> usize {
        1
    }

    fn memory(&self) -> Vec<f64> {
        vec![0.0]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.memory[0];
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        let [set, reset] = [now.inputs[0], now.inputs[1]];
        out.push(match now.memory[0] > HALF {
            true => HALF - reset,
            false => (HALF - set).max(reset - HALF),
        });
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let is = match now.inputs[1] > HALF {
            true => 0.0,
            false if now.inputs[0] > HALF => 1.0,
            false => now.memory[0],
        };
        (is != now.memory[0]).then(|| {
            to.memory[0] = is;
            ""
        })
    }

    fn jumps(&self) -> bool {
        true
    }
}

/// Reads its input at each beat as a whole number of so many bits.
pub struct Digits {
    most: f64,
    range: f64,
    every: f64,
}

impl Digits {
    pub fn new(bits: f64, range: f64, every: f64) -> Result<Digits, BlockError> {
        let has_bits = (1.0..=32.0).contains(&bits) && bits.fract() == 0.0;
        match has_bits && range > 0.0 && range.is_finite() && every > 0.0 && every.is_finite() {
            true => Ok(Digits {
                most: bits.exp2() - 1.0,
                range,
                every,
            }),
            false => BlockError::drawn("a converter has 1 to 32 bits, a range and a beat above 0"),
        }
    }

    pub fn number(&self, v: f64) -> f64 {
        (v / self.range * self.most).round().clamp(0.0, self.most)
    }

    pub fn back(&self, n: f64) -> f64 {
        n * self.range / self.most
    }
}

impl Part for Digits {
    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        2
    }

    /// The number, and which beat it is of.
    fn memory(&self) -> Vec<f64> {
        vec![0.0, f64::NEG_INFINITY]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.memory[0];
        out[1] = self.back(now.memory[0]);
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let own = beat(now.t, self.every);
        (own > now.memory[1]).then(|| {
            to.memory
                .copy_from_slice(&[self.number(now.inputs[0]), own]);
            ""
        })
    }

    fn next(&self, t: f64, _memory: &[f64]) -> Option<f64> {
        Some(next_beat(t, self.every))
    }

    fn jumps(&self) -> bool {
        true
    }
}

/// Reads two signals at each beat, for a system to be found from them.
pub struct Pair {
    every: f64,
}

impl Pair {
    pub fn new(every: f64) -> Result<Pair, BlockError> {
        match every > 0.0 && every.is_finite() {
            true => Ok(Pair { every }),
            false => BlockError::drawn("a beat takes longer than 0"),
        }
    }
}

impl Part for Pair {
    fn inputs(&self) -> usize {
        2
    }

    fn outputs(&self) -> usize {
        3
    }

    /// Both, and which beat they are of.
    fn memory(&self) -> Vec<f64> {
        vec![0.0, 0.0, -1.0]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out.copy_from_slice(now.memory);
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let own = beat(now.t, self.every);
        // What changes at the beat itself counts already for it.
        let is_now = (now.t - own * self.every).abs() <= 1e-6 * self.every;
        let is_other = is_now && now.inputs != &now.memory[..2];
        (own > now.memory[2] || is_other).then(|| {
            to.memory
                .copy_from_slice(&[now.inputs[0], now.inputs[1], own]);
            ""
        })
    }

    fn next(&self, t: f64, _memory: &[f64]) -> Option<f64> {
        Some(next_beat(t, self.every))
    }

    fn jumps(&self) -> bool {
        true
    }
}
