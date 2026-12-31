// SPDX-License-Identifier: AGPL-3.0-or-later
//! Levels in dB, the weighting of the ear and bands of frequencies. Design:
//! `docs/design/sound.md`, "Levels".

use std::f64::consts::FRAC_1_SQRT_2;

/// The pressure that counts as 0 dB, Pa: in air, and in water and other
/// liquids.
pub const IN_AIR: f64 = 20e-6;
pub const IN_LIQUID: f64 = 1e-6;
/// The power that counts as 0 dB, W.
pub const POWER: f64 = 1e-12;

/// The level of a tone whose pressure swings up to `peak`, against the root
/// of the mean square `reference`.
pub fn of_pressure(peak: f64, reference: f64) -> f64 {
    20.0 * (peak * FRAC_1_SQRT_2 / reference).log10()
}

pub fn of_power(power: f64, reference: f64) -> f64 {
    10.0 * (power / reference).log10()
}

/// Tones of different frequencies together: their energies add up.
pub fn together(levels: impl IntoIterator<Item = f64>) -> f64 {
    let sum: f64 = levels.into_iter().map(|l| 10f64.powf(0.1 * l)).sum();
    10.0 * sum.log10()
}

/// What the A weighting adds to the level of a tone, dB (IEC 61672-1:2013,
/// annex E). Zero at 1 kHz.
pub fn a_weighting(frequency: f64) -> f64 {
    let gain = |f: f64| {
        let f2 = f * f;
        let at = |corner: f64| f2 + corner * corner;
        let high = 12_194.217f64.powi(2);
        let middle = (at(107.652_65) * at(737.862_23)).sqrt();
        high * f2 * f2 / (at(20.598_997) * middle * at(12_194.217))
    };
    20.0 * (gain(frequency) / gain(1000.0)).log10()
}

/// What the B weighting adds, dB, as old meters have it. Zero at 1 kHz.
pub fn b_weighting(frequency: f64) -> f64 {
    let gain = |f: f64| {
        let f2 = f * f;
        let at = |corner: f64| f2 + corner * corner;
        let high = 12_194.217f64.powi(2);
        high * f2 * f / (at(20.598_997) * at(158.489_32).sqrt() * at(12_194.217))
    };
    20.0 * (gain(frequency) / gain(1000.0)).log10()
}

/// What the C weighting adds, dB, for loud sounds. Zero at 1 kHz.
pub fn c_weighting(frequency: f64) -> f64 {
    let gain = |f: f64| {
        let f2 = f * f;
        let at = |corner: f64| f2 + corner * corner;
        12_194.217f64.powi(2) * f2 / (at(20.598_997) * at(12_194.217))
    };
    20.0 * (gain(frequency) / gain(1000.0)).log10()
}

/// A band of frequencies, mostly a third of an octave wide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub low: f64,
    pub middle: f64,
    pub high: f64,
}

/// The bands whose middle lies from `low` to `high`, with the exact middles
/// `1000 * 10^(n/10)` of IEC 61260-1.
pub fn thirds(low: f64, high: f64) -> Vec<Band> {
    if !(low > 0.0 && high >= low && high.is_finite()) {
        return Vec::new();
    }
    // The names of the bands are rounded: 31.5 stands for 31.62.
    let number = |f: f64| 10.0 * (f / 1000.0).log10();
    let (first, last) = (number(low) - 0.1, number(high) + 0.1);
    (first.ceil() as i32..=last.floor() as i32)
        .map(|n| {
            let at = |half: f64| 1000.0 * 10f64.powf(0.1 * (f64::from(n) + half));
            Band {
                low: at(-0.5),
                middle: at(0.0),
                high: at(0.5),
            }
        })
        .collect()
}

/// The level of each band from levels of single tones over the frequency.
/// `None`: no tone lies in the band.
pub fn in_bands(bands: &[Band], tones: &[(f64, f64)]) -> Vec<Option<f64>> {
    let of = |b: &Band| {
        let own = tones.iter().filter(|t| (b.low..b.high).contains(&t.0));
        let own: Vec<f64> = own.map(|t| t.1).collect();
        (!own.is_empty()).then(|| together(own))
    };
    bands.iter().map(of).collect()
}

#[cfg(test)]
#[path = "levels_tests.rs"]
mod tests;
