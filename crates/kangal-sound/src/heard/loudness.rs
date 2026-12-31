// SPDX-License-Identifier: AGPL-3.0-or-later
//! The loudness of a steady sound by E. Zwicker's method, from the levels of
//! its bands a third of an octave wide, and its sharpness. Design:
//! `docs/design/heard-sound.md`, "Loudness".

use super::bands::BANDS;
use super::tables::*;
use crate::SoundError;

/// How the sound comes to the ear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Field {
    /// From the front.
    #[default]
    Free,
    /// From all sides alike.
    Diffuse,
}

/// Places on the scale of critical bands, 0.1 Bark apart.
pub const PLACES: usize = 240;
/// The most a band may have, dB: beyond, the method does not hold.
pub const HIGHEST: f64 = 120.0;

/// How a sound spreads over the ear.
#[derive(Clone, Debug, PartialEq)]
pub struct Loudness {
    /// 1 sone: a tone of 1 kHz at 40 dB.
    pub sones: f64,
    /// sone/Bark at 0.1, 0.2 ... 24 Bark.
    pub specific: Vec<f64>,
}

/// The loudness of steady `levels` in the bands from 25 Hz to 12.5 kHz.
pub fn loudness(levels: &[f64; BANDS], field: Field) -> Result<Loudness, SoundError> {
    if levels.iter().any(|l| l.is_nan() || *l > HIGHEST) {
        return Err(SoundError::BadValue(format!(
            "a loudness of more than {HIGHEST} dB in a band"
        )));
    }
    Ok(spread(&core(levels, field)))
}

/// The same loudness as a tone of 1 kHz of so many dB.
pub fn phon(sones: f64) -> f64 {
    if sones >= 1.0 {
        40.0 + 10.0 * sones.log2()
    } else {
        (40.0 * (sones + 0.0005).powf(0.35)).max(3.0)
    }
}

/// What the critical bands feel by themselves, sone/Bark; nothing in the
/// last one.
pub(super) fn core(levels: &[f64; BANDS], field: Field) -> [f64; 21] {
    let energy = |i: usize| {
        let row = (0..RANGES.len() - 1).find(|r| levels[i] <= RANGES[*r] - LOW[*r][i]);
        let lost = LOW[row.unwrap_or(RANGES.len() - 1)][i];
        10f64.powf(0.1 * (levels[i] + lost))
    };
    // The lowest three critical bands hold several thirds.
    let low = [0..6, 6..9, 9..11].map(|r| 10.0 * r.map(energy).sum::<f64>().log10());
    let mut out = [0.0; 21];
    for (i, out) in out.iter_mut().take(20).enumerate() {
        let mut level = if i < 3 { low[i] } else { levels[i + 8] } - EAR[i];
        if field == Field::Diffuse {
            level += ALL_SIDES[i];
        }
        if level <= QUIET[i] {
            continue;
        }
        let over = level - NARROWER[i] - QUIET[i];
        let size = 0.0635 * 10f64.powf(0.025 * QUIET[i]);
        let felt = size * ((0.75 + 0.25 * 10f64.powf(0.1 * over)).powf(0.25) - 1.0);
        *out = felt.max(0.0);
    }
    out[0] *= (0.4 + 0.32 * out[0].powf(0.2)).min(1.0);
    out
}

/// Each band spreads to higher places with slopes that get flatter: the whole
/// under the line of the highest is the loudness.
pub(super) fn spread(core: &[f64; 21]) -> Loudness {
    let last = STEPS.len() - 1;
    let mut specific = vec![0.0; PLACES];
    let mut place = 0;
    let (mut from, mut high, mut step) = (0.0, 0.0, last);
    let mut sones = 0.0;
    for (i, &own) in core.iter().enumerate() {
        let column = i.saturating_sub(1).min(7);
        while from < ENDS[i] - 1e-12 {
            let (to, low, slope);
            if high <= own {
                // It rises at once.
                if high < own {
                    step = STEPS.iter().position(|s| *s < own).unwrap_or(last);
                }
                (to, low, slope) = (ENDS[i], own, 0.0);
                high = own;
            } else {
                slope = SLOPES[step][column];
                let next = STEPS[step].max(own);
                let end = from + (high - next) / slope;
                (to, low) = if end > ENDS[i] {
                    (ENDS[i], high - (ENDS[i] - from) * slope)
                } else {
                    (end, next)
                };
            }
            sones += 0.5 * (to - from) * (high + low);
            while place < PLACES && 0.1 * (place + 1) as f64 <= to + 1e-9 {
                specific[place] = high - (0.1 * (place + 1) as f64 - from) * slope;
                place += 1;
            }
            while step < last && low <= STEPS[step] {
                step += 1;
            }
            (from, high) = (to, low);
        }
    }
    Loudness { sones, specific }
}

impl Loudness {
    pub fn phon(&self) -> f64 {
        phon(self.sones)
    }

    /// Where its middle lies on the scale of the ear, high places counted
    /// more; 1 acum: a narrow noise at 1 kHz with 60 dB (DIN 45692:2009).
    pub fn sharpness(&self) -> f64 {
        if self.sones < 1e-6 {
            return 0.0;
        }
        let of = |(i, n): (usize, &f64)| {
            let z = 0.1 * (i + 1) as f64;
            let weight = if z > 15.8 {
                0.15 * (0.42 * (z - 15.8)).exp() + 0.85
            } else {
                1.0
            };
            n * weight * z * 0.1
        };
        let sum: f64 = self.specific.iter().enumerate().map(of).sum();
        0.11 * sum / self.sones
    }
}

#[cfg(test)]
#[path = "loudness_tests.rs"]
mod tests;
