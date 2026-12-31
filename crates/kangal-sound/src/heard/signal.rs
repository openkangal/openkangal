// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pressure over time at even steps, its levels and the weightings of a
//! sound level meter. Design: `docs/design/heard-sound.md`, "Levels".

use super::fourier::{of_real, transform};
use crate::levels::{a_weighting, b_weighting, c_weighting, IN_AIR};
use crate::SoundError;

/// Pa at `rate` values in a second.
#[derive(Clone, Debug, PartialEq)]
pub struct Signal {
    pub rate: f64,
    pub values: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weighting {
    A,
    /// Between the two; old meters have it.
    B,
    C,
}

/// No sound at all has this level, dB.
pub(super) const SILENCE: f64 = -100.0;

/// The level of a mean pressure, Pa.
pub(super) fn level_of(mean: f64) -> f64 {
    (20.0 * (mean / IN_AIR).log10()).max(SILENCE)
}

/// Even steps shorter than this are not made of a table, Hz.
const FASTEST: f64 = 48_000.0;
/// Most values made of a table.
const MOST: f64 = 6e6;

impl Signal {
    /// A table over the time, s, straight between its points: at steps as
    /// short as its shortest, but none under those a sound needs.
    pub fn of_table(points: &[[f64; 2]]) -> Result<Signal, SoundError> {
        let bad = |what: &str| SoundError::BadValue(what.into());
        let good = points.iter().all(|p| p[0].is_finite() && p[1].is_finite());
        let rises = points.windows(2).all(|w| w[0][0] <= w[1][0]);
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return Err(bad("a table without points"));
        };
        let length = last[0] - first[0];
        if !good || !rises || !(length > 0.0) {
            return Err(bad("a table whose times do not rise"));
        }
        let steps = points.windows(2).map(|w| w[1][0] - w[0][0]);
        let shortest = steps.filter(|s| *s > 0.0).fold(length, f64::min);
        // Rounded: the times of a table are.
        let own = (1.0 / shortest).round().max(1.0);
        let rate = own.min(FASTEST);
        if length * rate > MOST {
            return Err(bad("a table so long"));
        }
        let mut at = 0;
        let count = (length * rate).round() as usize + 1;
        let value = |i: usize| {
            let t = first[0] + i as f64 / rate;
            while at + 2 < points.len() && points[at + 1][0] <= t {
                at += 1;
            }
            let [[t0, v0], [t1, v1]] = [points[at], points[at + 1]];
            let part = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 };
            v0 + part.clamp(0.0, 1.0) * (v1 - v0)
        };
        Ok(Signal {
            rate,
            values: (0..count).map(value).collect(),
        })
    }

    /// s.
    pub fn length(&self) -> f64 {
        self.values.len() as f64 / self.rate
    }

    pub fn check(&self) -> Result<(), SoundError> {
        if !(self.rate > 0.0 && self.rate.is_finite()) {
            return Err(SoundError::BadValue("the rate of a sound".into()));
        }
        if self.values.is_empty() || !self.values.iter().all(|v| v.is_finite()) {
            return Err(SoundError::BadValue("the values of a sound".into()));
        }
        Ok(())
    }

    /// Without its mean, which nobody hears.
    pub fn around_zero(mut self) -> Signal {
        let mean = self.values.iter().sum::<f64>() / self.values.len().max(1) as f64;
        self.values.iter_mut().for_each(|v| *v -= mean);
        self
    }

    /// The level of its mean energy, dB.
    pub fn level(&self) -> f64 {
        let sum: f64 = self.values.iter().map(|v| v * v).sum();
        level_of((sum / self.values.len() as f64).sqrt())
    }

    /// With the weights of a sound level meter at every frequency.
    pub fn weighted(&self, by: Weighting) -> Signal {
        let own = self.values.len();
        // Room behind it, so that the end does not run into the beginning.
        let length = (own + (0.1 * self.rate) as usize).next_power_of_two();
        let mut x = of_real(&self.values, length);
        for (k, v) in x.iter_mut().enumerate() {
            let line = k.min(length - k);
            let frequency = line as f64 * self.rate / length as f64;
            *v = if line == 0 {
                Default::default()
            } else {
                let gain = match by {
                    Weighting::A => a_weighting(frequency),
                    Weighting::B => b_weighting(frequency),
                    Weighting::C => c_weighting(frequency),
                };
                *v * 10f64.powf(0.05 * gain)
            };
        }
        transform(&mut x, true);
        Signal {
            rate: self.rate,
            values: x[..own].iter().map(|v| v.re).collect(),
        }
    }

    /// The level that follows with the time constant `lag` (fast 0.125 s,
    /// slow 1 s), at 100 times a second: time and dB.
    pub fn levels_over_time(&self, lag: f64) -> Vec<[f64; 2]> {
        let keep = (-1.0 / (self.rate * lag)).exp();
        let every = (self.rate / 100.0).round().max(1.0) as usize;
        let mut mean = 0.0;
        let mut out = Vec::with_capacity(self.values.len() / every + 1);
        for (i, v) in self.values.iter().enumerate() {
            mean = keep * mean + (1.0 - keep) * v * v;
            if (i + 1) % every == 0 || i + 1 == self.values.len() {
                out.push([(i + 1) as f64 / self.rate, level_of(mean.sqrt())]);
            }
        }
        out
    }
}
