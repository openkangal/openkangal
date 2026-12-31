// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ends of a way.

use crate::part::{Domain, Now, Part, Turned};
use crate::BlockError;

/// Fixed ends on both sides of a joint: it bounces off, and rests when it
/// would leave too slowly. Gives the way, and what the end pushes with.
pub struct HardStop {
    of: [Domain; 1],
    ends: [f64; 2],
    /// The share of the speed that comes back.
    back: f64,
    /// Below this speed it stays.
    rests: f64,
    start: f64,
}

/// Places in the memory: the end it rests at, -1 or 1, and whether it has
/// begun.
const END: usize = 0;
const BEGUN: usize = 1;

impl HardStop {
    pub fn new(
        of: Domain,
        ends: [f64; 2],
        back: f64,
        rests: f64,
        start: f64,
    ) -> Result<HardStop, BlockError> {
        if !(ends[0] < ends[1] && (ends[0]..=ends[1]).contains(&start)) {
            return BlockError::drawn("a stop needs its start between its two ends");
        }
        if !((0.0..=1.0).contains(&back) && rests > 0.0) {
            return BlockError::drawn(
                "a stop gives back between 0 and 1 of the speed, and has a speed above 0 below which things rest",
            );
        }
        Ok(HardStop {
            of: [of],
            ends,
            back,
            rests,
            start,
        })
    }

    fn left(&self, now: &Now) -> [f64; 2] {
        let x = now.states[0];
        match now.memory[END] == 0.0 {
            true => [x - self.ends[0], self.ends[1] - x],
            // It pushes away from itself and never pulls.
            false => [-now.memory[END] * now.reaction, 1.0],
        }
    }
}

impl Part for HardStop {
    fn outputs(&self) -> usize {
        2
    }

    fn joints(&self) -> &[Domain] {
        &self.of
    }

    fn states(&self) -> Vec<f64> {
        vec![self.start]
    }

    fn memory(&self) -> Vec<f64> {
        vec![0.0; 2]
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out.copy_from_slice(&[now.states[0], now.reaction]);
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.speeds[0];
    }

    fn through(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.reaction;
    }

    fn reacts(&self) -> bool {
        true
    }

    fn balance(&self, now: &Now, gains: &[f64]) -> f64 {
        match now.memory[END] == 0.0 {
            true => now.reaction,
            false => gains[0],
        }
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        out.extend(self.left(now));
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let (x, v) = (now.states[0], now.speeds[0]);
        let is_first = now.memory[BEGUN] == 0.0;
        to.memory[BEGUN] = 1.0;
        let [a, b] = self.left(now);
        let end = if is_first && v == 0.0 && x == self.ends[0] {
            -1.0
        } else if is_first && v == 0.0 && x == self.ends[1] {
            1.0
        } else if is_first {
            return Some("");
        } else if a < 0.0 {
            -1.0
        } else if b < 0.0 {
            1.0
        } else {
            return None;
        };
        if now.memory[END] != 0.0 {
            to.memory[END] = 0.0;
            return Some("leaves its end");
        }
        to.states[0] = self.ends[usize::from(end > 0.0)];
        if v * end < 0.0 {
            // Beyond it by rounding, and on its way back.
            return Some("");
        }
        let after = -self.back * v;
        if after.abs() < self.rests {
            to.speeds[0] = 0.0;
            to.memory[END] = end;
            return Some("rests at its end");
        }
        to.speeds[0] = after;
        Some("hits its end")
    }
}

/// Soft ends between two joints: beyond them a spring and a damper push back,
/// and never pull. Gives the way between the joints and what it pushes with.
pub struct SoftStop {
    pub of: [Domain; 2],
    pub ends: [f64; 2],
    pub stiffness: f64,
    pub damping: f64,
    pub start: f64,
}

impl SoftStop {
    /// What it would push with at that end if it could pull too, away from
    /// the end.
    fn push(&self, now: &Now, end: f64) -> f64 {
        let beyond = end * (now.states[0] - self.ends[usize::from(end > 0.0)]);
        let speed = end * (now.speeds[0] - now.speeds[1]);
        self.stiffness * beyond + self.damping * speed
    }

    /// What it puts into the first joint.
    fn into_first(&self, now: &Now) -> f64 {
        match now.memory[0] == 0.0 {
            true => 0.0,
            false => -now.memory[0] * self.push(now, now.memory[0]),
        }
    }
}

impl Part for SoftStop {
    fn outputs(&self) -> usize {
        2
    }

    fn joints(&self) -> &[Domain] {
        &self.of
    }

    fn states(&self) -> Vec<f64> {
        vec![self.start]
    }

    /// The end it is at, -1 or 1, and the one it has just come off.
    fn memory(&self) -> Vec<f64> {
        vec![0.0; 2]
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out.copy_from_slice(&[now.states[0], self.into_first(now)]);
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.speeds[0] - now.speeds[1];
    }

    fn through(&self, now: &Now, out: &mut [f64]) {
        let own = self.into_first(now);
        out.copy_from_slice(&[own, -own]);
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        let (at, off, x) = (now.memory[0], now.memory[1], now.states[0]);
        let inside = [x - self.ends[0], self.ends[1] - x];
        out.extend(match (at == 0.0, off == 0.0) {
            (false, _) => [self.push(now, at), 1.0],
            (true, true) => inside,
            // On its way out, still beyond the end: it counts again when it
            // is inside, or when it turns round.
            (true, false) => {
                let own = inside[usize::from(off > 0.0)];
                [-own, -off * (now.speeds[0] - now.speeds[1])]
            }
        });
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let mut all = Vec::new();
        self.holds(now, &mut all);
        if all.iter().all(|z| *z >= 0.0) {
            return None;
        }
        if now.memory[0] != 0.0 {
            to.memory.copy_from_slice(&[0.0, now.memory[0]]);
            return Some("leaves its end");
        }
        if now.memory[1] != 0.0 {
            let is_back = all[0] < 0.0;
            to.memory[0] = if is_back { 0.0 } else { now.memory[1] };
            to.memory[1] = 0.0;
            return Some("");
        }
        to.memory[0] = if all[0] < 0.0 { -1.0 } else { 1.0 };
        Some("hits its end")
    }
}
