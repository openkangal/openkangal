// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is done with a recording before it is judged: a piece of it, a band
//! of it, more values in between, its true pressure. The recording itself
//! never changes. Design: `docs/design/heard-sound.md`, "Recordings".

use super::fourier::{of_real, transform};
use super::Signal;
use crate::levels::IN_AIR;
use crate::SoundError;
use kangal_linsolve::c64;
use std::f64::consts::{PI, SQRT_2};

/// How long a cut sound comes and goes, s.
const SOFT: f64 = 0.005;
/// A calibrator sounds with 1 kHz; its level is read in pieces, s, that may
/// differ by so much, dB.
const CALIBRATOR: f64 = 1000.0;
const PIECE: f64 = 0.125;
const STEADY: f64 = 0.2;

impl Signal {
    /// From `from` to `to`, s, with soft ends.
    pub fn cut(&self, from: f64, to: f64) -> Result<Signal, SoundError> {
        let count = self.values.len();
        let at = |t: f64| ((t.max(0.0) * self.rate).round() as usize).min(count);
        let (first, last) = (at(from), at(to));
        let bad = || {
            let own = self.length();
            SoundError::BadValue(format!("a piece from {from} to {to} s of {own:.3} s"))
        };
        let own = self.values.get(first..last).filter(|v| v.len() > 1);
        let mut values = own.ok_or_else(bad)?.to_vec();
        let count = values.len();
        let soft = ((SOFT * self.rate) as usize).min(count / 2);
        for i in 0..soft {
            let by = 0.5 - 0.5 * (PI * (i as f64 + 0.5) / soft as f64).cos();
            values[i] *= by;
            values[count - 1 - i] *= by;
        }
        Ok(Signal {
            rate: self.rate,
            values,
        })
    }

    /// With each line of the spectrum times `gain` of its frequency, which
    /// turns no phase.
    fn filtered(&self, gain: impl Fn(f64) -> f64) -> Signal {
        let own = self.values.len();
        let length = (own + (0.1 * self.rate) as usize).next_power_of_two();
        let mut x = of_real(&self.values, length);
        for (k, v) in x.iter_mut().enumerate() {
            *v *= gain(k.min(length - k) as f64 * self.rate / length as f64);
        }
        transform(&mut x, true);
        Signal {
            rate: self.rate,
            values: x[..own].iter().map(|v| v.re).collect(),
        }
    }

    /// Only what lies between `low` and `high`, Hz, with the slopes of a
    /// filter of the third order (3 dB less at both). `low` may be zero,
    /// `high` endless.
    pub fn between(&self, low: f64, high: f64) -> Signal {
        self.filtered(|f| {
            // Endless at 0 Hz, of which then nothing is left.
            let below = if low > 0.0 { (low / f).powi(6) } else { 0.0 };
            1.0 / ((1.0 + below) * (1.0 + (f / high).powi(6))).sqrt()
        })
    }

    /// Nothing above `high`, Hz, with a steep end.
    pub(super) fn below(&self, high: f64) -> Signal {
        self.filtered(|f| 1.0 / (1.0 + (f / high).powi(32)).sqrt())
    }

    /// The same with twice as many values.
    pub(super) fn doubled(&self) -> Signal {
        let own = self.values.len();
        let length = (own + (0.1 * self.rate) as usize).next_power_of_two();
        let x = of_real(&self.values, length);
        let mut y = vec![c64::default(); 2 * length];
        let half = length / 2;
        y[..half].copy_from_slice(&x[..half]);
        y[2 * length - half + 1..].copy_from_slice(&x[half + 1..]);
        // The line at half the rate is that of both sides.
        y[half] = x[half] * 0.5;
        y[2 * length - half] = x[half] * 0.5;
        transform(&mut y, true);
        Signal {
            rate: 2.0 * self.rate,
            values: y[..2 * own].iter().map(|v| 2.0 * v.re).collect(),
        }
    }

    /// Each value times `by`.
    pub fn times(mut self, by: f64) -> Signal {
        self.values.iter_mut().for_each(|v| *v *= by);
        self
    }

    /// `self` is the sound of a calibrator of `level` dB as a file holds it:
    /// the pressure a full value stands for, Pa.
    pub fn full_by_calibrator(&self, level: f64) -> Result<f64, SoundError> {
        let bad = |why: &str| Err(SoundError::BadValue(format!("a calibrator {why}")));
        let edge = self.values.len() / 10;
        let heard = self.between(CALIBRATOR / SQRT_2, CALIBRATOR * SQRT_2);
        let own = &heard.values[edge..self.values.len() - edge];
        let mean = |v: &[f64]| (v.iter().map(|v| v * v).sum::<f64>() / v.len() as f64).sqrt();
        let pieces = own.chunks_exact(((PIECE * self.rate) as usize).max(1));
        let levels: Vec<f64> = pieces.map(|p| 20.0 * mean(p).log10()).collect();
        if levels.len() < 4 {
            return bad("heard for less than 0.7 s");
        }
        let low = levels.iter().copied().fold(f64::INFINITY, f64::min);
        let high = levels.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if !(high - low <= STEADY) {
            return bad("whose 1 kHz do not sound steadily there");
        }
        // At the middle of the octave both slopes take a part of 1 + 1/8.
        Ok(IN_AIR * 10f64.powf(0.05 * level) / (1.125 * mean(own)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::unevenness::swelling;
    use super::*;

    fn tone(frequency: f64, level: f64, length: f64) -> Signal {
        swelling(frequency, level, 0.0, 0.0, length)
    }

    #[test]
    fn a_calibrator_says_what_a_full_value_is() {
        // As a file holds 94 dB with 2.5 Pa as its highest value, among hum.
        let hum = tone(50.0, 80.0, 2.0);
        let mut own = tone(1000.0, 94.0, 2.0);
        own.values
            .iter_mut()
            .zip(&hum.values)
            .for_each(|(v, h)| *v += h);
        let full = own.times(1.0 / 2.5).full_by_calibrator(94.0).unwrap();
        assert!((full / 2.5 - 1.0).abs() < 1e-3, "{full}");
        let swings = swelling(1000.0, 94.0, 2.0, 0.3, 2.0);
        assert!(swings.full_by_calibrator(94.0).is_err());
        assert!(tone(1000.0, 94.0, 0.4).full_by_calibrator(94.0).is_err());
    }

    #[test]
    fn a_band_keeps_what_is_in_it() {
        let own = tone(1000.0, 80.0, 1.0);
        // Three decibels at the border, nothing in the middle.
        for (low, high, less) in [
            (1000.0, 8000.0, 3.01),
            (50.0, 1000.0, 3.01),
            (100.0, 1e4, 0.0),
        ] {
            let got = own.between(low, high).level();
            assert!((got - (80.0 - less)).abs() < 0.1, "{low} {high}: {got}");
        }
        assert!(own.between(0.0, f64::INFINITY).level() > 79.99);
        // What is left is the hard beginning and end.
        assert!(own.below(500.0).level() < 50.0);
    }

    #[test]
    fn a_cut_and_a_doubled_sound_are_the_same_sound() {
        let own = tone(440.0, 80.0, 1.0);
        let cut = own.cut(0.25, 0.75).unwrap();
        assert_eq!(cut.values.len(), 24_000);
        assert_eq!(cut.values[12_000], own.values[24_000]);
        assert!(cut.values[0].abs() < 1e-6);
        assert!(own.cut(0.9, 0.2).is_err() && own.cut(2.0, 3.0).is_err());
        let twice = own.doubled();
        assert_eq!((twice.rate, twice.values.len()), (96_000.0, 96_000));
        let known = tone(440.0, 80.0, 1.0);
        for i in 10_000..11_000 {
            assert!((twice.values[2 * i] - known.values[i]).abs() < 1e-6);
        }
    }
}
