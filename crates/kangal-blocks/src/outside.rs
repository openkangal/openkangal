// SPDX-License-Identifier: AGPL-3.0-or-later
//! Something that goes on by steps of its own, a packed model most of all, as
//! a block. At each beat it reads its inputs and goes on to the next beat;
//! what came out is shown there. In a loop it is therefore a beat late.

use crate::part::{Now, Part, Turned};
use crate::signals::{beat, next_beat, number};
use crate::BlockError;
use kangal_packed::together::{Member, Went};

pub struct Outside {
    member: Box<dyn Member>,
    /// Inputs and outputs by the numbers the member has for them.
    inputs: Vec<usize>,
    outputs: Vec<usize>,
    every: f64,
    /// What came out of the steps it went ahead.
    ahead: Vec<f64>,
    /// The last beat it went on from.
    went: f64,
    ended: bool,
    /// The memory it begins with.
    first: Vec<f64>,
}

impl Outside {
    /// `member` stands at time 0.
    pub fn new(
        mut member: Box<dyn Member>,
        inputs: Vec<usize>,
        outputs: Vec<usize>,
        every: f64,
    ) -> Result<Outside, BlockError> {
        if !(every > 0.0 && every.is_finite()) {
            return BlockError::drawn("a beat takes longer than 0");
        }
        let ahead: Result<Vec<f64>, _> = outputs.iter().map(|o| member.get(*o)).collect();
        let ahead = ahead.map_err(|e| BlockError::Unsolved(e.to_string()))?;
        let mut first = vec![f64::NEG_INFINITY, 0.0];
        first.extend(&ahead);
        Ok(Outside {
            member,
            inputs,
            outputs,
            every,
            ahead,
            went: f64::NEG_INFINITY,
            ended: false,
            first,
        })
    }
}

impl Part for Outside {
    fn inputs(&self) -> usize {
        self.inputs.len()
    }

    fn outputs(&self) -> usize {
        self.outputs.len()
    }

    /// The beat, whether the end came with it, and what is shown.
    fn memory(&self) -> Vec<f64> {
        self.first.clone()
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out.copy_from_slice(&now.memory[2..]);
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let beat = beat(now.t, self.every);
        (beat > now.memory[0]).then(|| {
            to.memory[0] = beat;
            to.memory[1] = number(self.ended);
            to.memory[2..].copy_from_slice(&self.ahead);
            match self.ended {
                true => "wants the end",
                false => "",
            }
        })
    }

    fn next(&self, t: f64, _memory: &[f64]) -> Option<f64> {
        Some(next_beat(t, self.every))
    }

    fn pass(&mut self, now: &Now, settled: bool) -> Result<(), String> {
        let beat = now.memory[0];
        if !settled || beat <= self.went || self.ended {
            return Ok(());
        }
        self.went = beat;
        let told = |e: kangal_packed::PackedError| e.to_string();
        for (i, v) in self.inputs.iter().zip(now.inputs) {
            self.member.set(*i, *v, 0.0).map_err(told)?;
        }
        let from = beat * self.every;
        let went = self.member.step(from, (beat + 1.0) * self.every - from);
        self.ended = went.map_err(told)? == Went::Ended;
        for (v, o) in self.ahead.iter_mut().zip(&self.outputs) {
            *v = self.member.get(*o).map_err(told)?;
        }
        Ok(())
    }

    fn is_over(&self, memory: &[f64]) -> bool {
        memory[1] > 0.0
    }

    fn jumps(&self) -> bool {
        true
    }
}
