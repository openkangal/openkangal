// SPDX-License-Identifier: AGPL-3.0-or-later
//! A controller with a proportional, an integral and a differential part. Its
//! output has limits, and while it is at one the integral follows what is
//! really given, so that it does not run away (Astrom and Murray, chapter 10).

use crate::part::{Now, Part, Turned};
use crate::BlockError;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controller {
    pub gain: f64,
    /// Time of the integral, s; endless: there is none.
    pub integral: f64,
    /// Time of the differential part, s; 0: there is none.
    pub slope: f64,
    /// The share of the wish in the proportional part.
    pub weight: f64,
    pub limits: [f64; 2],
    /// How soon the integral follows at a limit, s; endless: not at all.
    pub follow: f64,
}

/// The differential part is smoothed over so much of its time.
const SMOOTH: f64 = 0.1;

/// 1 over a time, 0 when it is endless.
fn per(time: f64) -> f64 {
    match time.is_finite() {
        true => 1.0 / time,
        false => 0.0,
    }
}

impl Controller {
    /// With the usual time to follow.
    pub fn new(
        gain: f64,
        integral: f64,
        slope: f64,
        limits: [f64; 2],
    ) -> Result<Controller, BlockError> {
        let is_good = gain.is_finite() && integral > 0.0 && slope >= 0.0 && slope.is_finite();
        if !(is_good && limits[0] < limits[1]) {
            return BlockError::drawn(
                "a controller needs times that are not below 0 and a lower limit below the upper one",
            );
        }
        Ok(Controller {
            gain,
            integral,
            slope,
            weight: 1.0,
            limits,
            follow: match slope > 0.0 && integral.is_finite() {
                true => (integral * slope).sqrt(),
                false => integral,
            },
        })
    }

    /// What it would give without limits.
    fn wish(&self, now: &Now) -> f64 {
        let (r, y) = (now.inputs[0], now.inputs[1]);
        let slope = match self.slope > 0.0 {
            true => -self.gain / SMOOTH * (y - now.states[1]),
            false => 0.0,
        };
        self.gain * (self.weight * r - y) + now.states[0] + slope
    }

    /// What it gives, `v` without limits.
    fn given(&self, now: &Now, v: f64) -> f64 {
        match now.memory[0] {
            at if at < 0.0 => self.limits[0],
            at if at > 0.0 => self.limits[1],
            _ => v,
        }
    }

    fn left(&self, now: &Now) -> [f64; 2] {
        let v = self.wish(now);
        let [low, high] = self.limits;
        match now.memory[0] {
            at if at < 0.0 => [low - v, 1.0],
            at if at > 0.0 => [v - high, 1.0],
            _ => [v - low, high - v],
        }
    }
}

/// Inputs: the wish and what is measured.
impl Part for Controller {
    fn inputs(&self) -> usize {
        2
    }

    fn outputs(&self) -> usize {
        1
    }

    /// The integral, and the measured value smoothed.
    fn states(&self) -> Vec<f64> {
        vec![0.0; 2]
    }

    /// -1 and 1: at that limit; and whether it has begun.
    fn memory(&self) -> Vec<f64> {
        vec![0.0; 2]
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = self.given(now, self.wish(now));
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        let (r, y) = (now.inputs[0], now.inputs[1]);
        let v = self.wish(now);
        let back = per(self.follow) * (self.given(now, v) - v);
        out[0] = self.gain * per(self.integral) * (r - y) + back;
        out[1] = match self.slope > 0.0 {
            true => (y - now.states[1]) / (SMOOTH * self.slope),
            false => 0.0,
        };
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        out.extend(self.left(now));
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        if now.memory[1] == 0.0 {
            // No blow from a value that was there before.
            to.memory[1] = 1.0;
            to.states[1] = now.inputs[1];
            return Some("");
        }
        let [a, b] = self.left(now);
        if a >= 0.0 && b >= 0.0 {
            return None;
        }
        if now.memory[0] != 0.0 {
            to.memory[0] = 0.0;
            return Some("");
        }
        to.memory[0] = if a < 0.0 { -1.0 } else { 1.0 };
        Some("at its limit")
    }
}

/// The same as a program runs it: at each beat it reads, counts and gives,
/// and what it gives stays until the next.
pub struct SampledController {
    of: Controller,
    every: f64,
}

impl SampledController {
    pub fn new(of: Controller, every: f64) -> Result<SampledController, BlockError> {
        match every > 0.0 && every.is_finite() {
            true => Ok(SampledController { of, every }),
            false => BlockError::drawn("a beat takes longer than 0"),
        }
    }
}

impl Part for SampledController {
    fn jumps(&self) -> bool {
        true
    }

    fn inputs(&self) -> usize {
        2
    }

    fn outputs(&self) -> usize {
        1
    }

    /// What it gives, the beat, the integral, the differential part and the
    /// value measured before.
    fn memory(&self) -> Vec<f64> {
        vec![0.0, f64::NEG_INFINITY, 0.0, 0.0, 0.0]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.memory[0];
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let beat = super::beat(now.t, self.every);
        if beat <= now.memory[1] {
            return None;
        }
        let (of, every) = (&self.of, self.every);
        let (r, y) = (now.inputs[0], now.inputs[1]);
        let (integral, slope) = (now.memory[2], now.memory[3]);
        let old = match now.memory[1].is_finite() {
            true => now.memory[4],
            false => y,
        };
        let smooth = SMOOTH * of.slope;
        let slope = match of.slope > 0.0 {
            true => (smooth * slope - of.gain * of.slope * (y - old)) / (smooth + every),
            false => 0.0,
        };
        let v = of.gain * (of.weight * r - y) + integral + slope;
        let u = v.clamp(of.limits[0], of.limits[1]);
        let grown = of.gain * every * per(of.integral) * (r - y);
        let back = (every * per(of.follow)).min(1.0) * (u - v);
        let next = integral + grown + back;
        to.memory.copy_from_slice(&[u, beat, next, slope, y]);
        Some("")
    }

    fn next(&self, t: f64, _memory: &[f64]) -> Option<f64> {
        Some(super::next_beat(t, self.every))
    }
}
