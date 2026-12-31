// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dry friction: a clutch, a brake, a slide on its way. It slides one way,
//! slides the other way, or sticks. Where it sticks its joints move as one,
//! and what that takes is an unknown: this is Karnopp's idea without a band
//! of small speeds, since the moments are searched for.

use crate::part::{Domain, Now, Part, Turned};

/// The input is what it holds back with while it slides; it sticks up to
/// `holds` times that. Gives what goes through it, and the heat it makes.
pub struct Friction {
    pub of: [Domain; 2],
    pub holds: f64,
}

/// Places in the memory: the way it slides or 0; the speed at which it broke
/// away, all but 0; whether it has begun.
const WAY: usize = 0;
const REST: usize = 1;
const BEGUN: usize = 2;

impl Friction {
    fn pull(&self, now: &Now) -> f64 {
        match now.memory[WAY] == 0.0 {
            true => now.reaction,
            false => now.memory[WAY] * now.inputs[0].max(0.0),
        }
    }

    fn left(&self, now: &Now) -> [f64; 2] {
        let way = now.memory[WAY];
        if way == 0.0 {
            let most = self.holds.max(1.0) * now.inputs[0].max(0.0);
            return [most - now.reaction, most + now.reaction];
        }
        let speed = now.speeds[0] - now.speeds[1];
        [way * (speed - now.memory[REST]), 1.0]
    }
}

impl Part for Friction {
    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        2
    }

    fn joints(&self) -> &[Domain] {
        &self.of
    }

    fn memory(&self) -> Vec<f64> {
        vec![0.0; 3]
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        let pull = self.pull(now);
        out.copy_from_slice(&[pull, pull * (now.speeds[0] - now.speeds[1])]);
    }

    fn through(&self, now: &Now, out: &mut [f64]) {
        let pull = self.pull(now);
        out.copy_from_slice(&[-pull, pull]);
    }

    fn reacts(&self) -> bool {
        true
    }

    fn balance(&self, now: &Now, gains: &[f64]) -> f64 {
        match now.memory[WAY] == 0.0 {
            true => gains[0] - gains[1],
            false => now.reaction,
        }
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        out.extend(self.left(now));
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let speed = now.speeds[0] - now.speeds[1];
        if now.memory[BEGUN] == 0.0 {
            to.memory[BEGUN] = 1.0;
            to.memory[WAY] = if speed == 0.0 { 0.0 } else { speed.signum() };
            return Some("");
        }
        let [a, b] = self.left(now);
        if a >= 0.0 && b >= 0.0 {
            return None;
        }
        if now.memory[WAY] != 0.0 {
            // Whether it stays so shows when what it takes is known.
            to.memory[WAY] = 0.0;
            return Some("sticks");
        }
        to.memory[WAY] = if a < 0.0 { 1.0 } else { -1.0 };
        to.memory[REST] = speed;
        Some("slides")
    }
}
