// SPDX-License-Identifier: AGPL-3.0-or-later
//! Waves: how long one is, and how the height of a sea is spread over its periods.

use std::f64::consts::TAU;

/// m/s²
pub const G: f64 = 9.806_65;

/// Turns over a metre, times 2π, of a wave of `omega`, 1/s, in water `deep` m deep:
/// `omega² = g k tanh(k deep)`.
pub fn wave_number(omega: f64, deep: f64, g: f64) -> f64 {
    let far = omega * omega / g;
    let mut k = far / (far * deep).tanh().sqrt();
    for _ in 0..50 {
        let t = (k * deep).tanh();
        let off = g * k * t - far * g;
        let step = off / (g * t + g * k * deep * (1.0 - t * t));
        k -= step;
        if step.abs() < 1e-14 * k {
            break;
        }
    }
    k
}

/// A sea by the height of its waves and the period of the strongest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sea {
    /// The mean of the highest third, m.
    pub height: f64,
    /// s
    pub peak: f64,
    /// How sharp the peak is: 1 for an open sea fully grown, 3.3 for one that grows.
    pub sharp: f64,
}

/// What the spectrum says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waves {
    /// Its size `al`, a pure number.
    pub size: f64,
    /// The mean period between crossings of the level, and the mean of all periods, s.
    pub crossing: f64,
    pub mean: f64,
}

impl Sea {
    /// Its shape at `omega`; the size is that of [`Waves::size`].
    fn shape(&self, omega: f64) -> f64 {
        let top = TAU / self.peak;
        let wide = if omega <= top { 0.07 } else { 0.09 };
        let off = (omega - top) / (wide * top);
        let sharp = self.sharp.powf((-0.5 * off * off).exp());
        omega.powi(-5) * (-1.25 * (top / omega).powi(4)).exp() * sharp
    }

    /// `g`: the pull, m/s². Summed from 0.3 to 40 times the peak.
    pub fn waves(&self, g: f64) -> Waves {
        const STEPS: usize = 20_000;
        let top = TAU / self.peak;
        let step = top * 39.7 / STEPS as f64;
        let mut sums = [0.0; 3];
        for i in 0..=STEPS {
            let omega = 0.3 * top + step * i as f64;
            let part = if i == 0 || i == STEPS { 0.5 } else { 1.0 };
            let s = part * step * self.shape(omega);
            for (n, sum) in sums.iter_mut().enumerate() {
                *sum += s * omega.powi(n as i32);
            }
        }
        let whole = self.height * self.height / 16.0 / sums[0];
        Waves {
            size: whole / (g * g),
            crossing: TAU * (sums[0] / sums[2]).sqrt(),
            mean: TAU * sums[0] / sums[1],
        }
    }
}
