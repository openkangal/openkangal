// SPDX-License-Identifier: AGPL-3.0-or-later
//! A value as a sensor tells it: late, a little off, with noise, in steps.

use crate::part::{Now, Part, Turned};
use crate::BlockError;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sensor {
    /// How late it follows, s.
    pub lag: f64,
    pub offset: f64,
    /// Of the offset, 1/s.
    pub drift: f64,
    /// Standard deviation.
    pub noise: f64,
    /// The smallest step it can tell; 0: any.
    pub step: f64,
    /// It reads at each beat, s; 0: always, without noise and steps.
    pub every: f64,
    /// Another number, another noise.
    pub seed: u64,
}

impl Sensor {
    pub fn check(self) -> Result<Sensor, BlockError> {
        let all = [self.lag, self.noise, self.step, self.every];
        if !all.iter().all(|v| *v >= 0.0 && v.is_finite()) {
            return BlockError::drawn("lag, noise, step and beat of a sensor are not below 0");
        }
        if self.every == 0.0 && (self.noise > 0.0 || self.step > 0.0) {
            return BlockError::drawn("noise and steps of a sensor need a beat");
        }
        Ok(self)
    }

    fn follows(&self) -> bool {
        self.lag > 0.0
    }

    fn told(&self, now: &Now) -> f64 {
        let v = match self.follows() {
            true => now.states[0],
            false => now.inputs[0],
        };
        v + self.offset + self.drift * now.t
    }
}

/// Bits that look like chance, always the same for one number (splitmix64).
fn mixed(n: u64) -> u64 {
    let z = n.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A normal random value of size 1 for beat `n` (Box and Muller 1958).
fn normal(seed: u64, n: u64) -> f64 {
    let even = |k: u64| (mixed(mixed(seed) ^ k) >> 11) as f64 / (1u64 << 53) as f64;
    let (a, b) = (even(2 * n), even(2 * n + 1));
    (-2.0 * (1.0 - a).ln()).sqrt() * (TAU * b).cos()
}

impl Part for Sensor {
    fn jumps(&self) -> bool {
        self.every > 0.0
    }

    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    fn states(&self) -> Vec<f64> {
        vec![0.0; usize::from(self.follows())]
    }

    /// What it tells, the beat, and whether it has begun.
    fn memory(&self) -> Vec<f64> {
        vec![0.0, f64::NEG_INFINITY, 0.0]
    }

    fn is_direct(&self) -> bool {
        self.every == 0.0 && !self.follows()
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = match self.every > 0.0 {
            true => now.memory[0],
            false => self.told(now),
        };
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        if self.follows() {
            out[0] = (now.inputs[0] - now.states[0]) / self.lag;
        }
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        if now.memory[2] == 0.0 {
            // It was there long before the start.
            to.memory[2] = 1.0;
            if self.follows() {
                to.states[0] = now.inputs[0];
            }
            return Some("");
        }
        if self.every == 0.0 {
            return None;
        }
        let beat = super::beat(now.t, self.every);
        (beat > now.memory[1]).then(|| {
            let v = self.told(now) + self.noise * normal(self.seed, beat.max(0.0) as u64);
            to.memory[0] = match self.step > 0.0 {
                true => self.step * (v / self.step).round(),
                false => v,
            };
            to.memory[1] = beat;
            ""
        })
    }

    fn next(&self, t: f64, _memory: &[f64]) -> Option<f64> {
        (self.every > 0.0).then(|| super::next_beat(t, self.every))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_has_its_size_and_is_the_same_again() {
        let all: Vec<f64> = (0..20_000).map(|n| normal(7, n)).collect();
        let mean = all.iter().sum::<f64>() / 2e4;
        let size = (all.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / 2e4).sqrt();
        assert!(
            mean.abs() < 0.03 && (size - 1.0).abs() < 0.03,
            "{mean} {size}"
        );
        assert_eq!(normal(7, 5), all[5]);
        assert_ne!(normal(8, 5), all[5]);
    }
}
