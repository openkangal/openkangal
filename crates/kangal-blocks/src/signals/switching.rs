// SPDX-License-Identifier: AGPL-3.0-or-later
//! What jumps. Yes is 1 and no is 0; as an input anything above a half is yes.

use super::number;
use crate::part::{Now, Part, Turned};
use crate::BlockError;

/// On above `high`, off below `low`, between them as it was.
pub struct Relay {
    low: f64,
    high: f64,
    /// What it gives when off and on.
    gives: [f64; 2],
    on: bool,
}

impl Relay {
    pub fn new(low: f64, high: f64, gives: [f64; 2], on: bool) -> Result<Relay, BlockError> {
        match low < high {
            true => Ok(Relay {
                low,
                high,
                gives,
                on,
            }),
            false => BlockError::drawn("a relay needs a band: off below on"),
        }
    }

    fn left(&self, now: &Now) -> f64 {
        match now.memory[0] > 0.0 {
            true => now.inputs[0] - self.low,
            false => self.high - now.inputs[0],
        }
    }
}

impl Part for Relay {
    fn jumps(&self) -> bool {
        true
    }

    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    fn memory(&self) -> Vec<f64> {
        vec![number(self.on)]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = self.gives[usize::from(now.memory[0] > 0.0)];
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        out.push(self.left(now));
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        (self.left(now) < 0.0).then(|| {
            let on = now.memory[0] == 0.0;
            to.memory[0] = number(on);
            match on {
                true => "on",
                false => "off",
            }
        })
    }
}

/// 0 or more as long as `memory` still says rightly whether a is above b.
fn left(memory: f64, a: f64, b: f64) -> f64 {
    match memory > 0.0 {
        true => a - b,
        false => b - a,
    }
}

/// Is the first input above the second?
pub struct Compare;

impl Part for Compare {
    fn jumps(&self) -> bool {
        true
    }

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
        out.push(left(now.memory[0], now.inputs[0], now.inputs[1]));
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        (left(now.memory[0], now.inputs[0], now.inputs[1]) < 0.0).then(|| {
            to.memory[0] = 1.0 - now.memory[0];
            ""
        })
    }
}

/// The first input while the third is above `at`, else the second.
pub struct Switch {
    pub at: f64,
}

impl Part for Switch {
    fn inputs(&self) -> usize {
        3
    }

    fn outputs(&self) -> usize {
        1
    }

    fn memory(&self) -> Vec<f64> {
        vec![0.0]
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.inputs[usize::from(now.memory[0] == 0.0)];
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        out.push(left(now.memory[0], now.inputs[2], self.at));
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        (left(now.memory[0], now.inputs[2], self.at) < 0.0).then(|| {
            to.memory[0] = 1.0 - now.memory[0];
            "switched"
        })
    }
}

/// Of inputs that are yes or no.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logic {
    And,
    Or,
    Not,
}

impl Part for Logic {
    fn jumps(&self) -> bool {
        true
    }

    fn inputs(&self) -> usize {
        match self {
            Logic::Not => 1,
            _ => 2,
        }
    }

    fn outputs(&self) -> usize {
        1
    }

    /// Of each input whether it is yes.
    fn memory(&self) -> Vec<f64> {
        vec![0.0; self.inputs()]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        let mut yes = now.memory.iter().map(|m| *m > 0.0);
        out[0] = number(match self {
            Logic::And => yes.all(|y| y),
            Logic::Or => yes.any(|y| y),
            Logic::Not => !yes.any(|y| y),
        });
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        let all = now.memory.iter().zip(now.inputs);
        out.extend(all.map(|(m, u)| left(*m, *u, 0.5)));
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let mut any = false;
        for (m, u) in to.memory.iter_mut().zip(now.inputs) {
            if left(*m, *u, 0.5) < 0.0 {
                *m = 1.0 - *m;
                any = true;
            }
        }
        any.then_some("")
    }
}

/// Reads its input at each beat and gives that until the next.
pub struct Hold {
    every: f64,
}

impl Hold {
    pub fn new(every: f64) -> Result<Hold, BlockError> {
        match every > 0.0 && every.is_finite() {
            true => Ok(Hold { every }),
            false => BlockError::drawn("a beat takes longer than 0"),
        }
    }
}

impl Part for Hold {
    fn jumps(&self) -> bool {
        true
    }

    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    /// The value, and which beat it is of.
    fn memory(&self) -> Vec<f64> {
        vec![0.0, f64::NEG_INFINITY]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.memory[0];
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let beat = super::beat(now.t, self.every);
        (beat > now.memory[1]).then(|| {
            to.memory.copy_from_slice(&[now.inputs[0], beat]);
            ""
        })
    }

    fn next(&self, t: f64, _memory: &[f64]) -> Option<f64> {
        Some(super::next_beat(t, self.every))
    }
}
