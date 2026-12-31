// SPDX-License-Identifier: AGPL-3.0-or-later
//! Slanted slots or magnets: the section turns along the length, so waves
//! shorter than the main one cancel (docs/design/machines.md, "Slant").

use std::f64::consts::TAU;

/// The angle the rotor is turned by from one end of the iron to the other,
/// against the stator, rad; with current the length is taken in slices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slant {
    pub angle: f64,
    pub slices: usize,
}

impl Slant {
    pub const NONE: Slant = Slant {
        angle: 0.0,
        slices: 1,
    };

    /// What is left of a wave that goes `order` times round the axis.
    pub fn factor(&self, order: f64) -> f64 {
        sine_over(0.5 * order * self.angle)
    }

    /// The same when the mean is that of the slices.
    pub fn factor_of_slices(&self, order: f64) -> f64 {
        let own = self.offsets();
        own.iter().map(|d| (order * d).cos()).sum::<f64>() / own.len() as f64
    }

    /// How far each slice is turned, their mean 0.
    pub fn offsets(&self) -> Vec<f64> {
        if self.angle == 0.0 {
            return vec![0.0];
        }
        let n = self.slices.max(1);
        let at = |i: usize| self.angle * ((i as f64 + 0.5) / n as f64 - 0.5);
        (0..n).map(at).collect()
    }

    /// The mean over the slant of evenly spaced `values` over a period that
    /// goes `order` times round the axis. Without current every place along the
    /// length is as it is alone, so this has no slices.
    pub(crate) fn mean_of(&self, values: &[f64], order: f64) -> Vec<f64> {
        let n = values.len();
        if self.angle == 0.0 || n == 0 {
            return values.to_vec();
        }
        let mut out = vec![0.0; n];
        for k in 0..=n / 2 {
            let mut wave = [0.0; 2];
            for (i, v) in values.iter().enumerate() {
                let (s, c) = (TAU * (k * i % n) as f64 / n as f64).sin_cos();
                wave[0] += v * c;
                wave[1] += v * s;
            }
            let twice = if k == 0 || 2 * k == n { 1.0 } else { 2.0 };
            let part = twice / n as f64 * self.factor(k as f64 * order);
            for (i, out) in out.iter_mut().enumerate() {
                let (s, c) = (TAU * (k * i % n) as f64 / n as f64).sin_cos();
                *out += part * (wave[0] * c + wave[1] * s);
            }
        }
        out
    }
}

fn sine_over(x: f64) -> f64 {
    if x.abs() < 1e-6 {
        1.0 - x * x / 6.0
    } else {
        x.sin() / x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One slot of 36, two pairs of poles.
    #[test]
    fn waves_shrink_as_known() {
        let slant = |slices| Slant {
            angle: TAU / 36.0,
            slices,
        };
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} {b}");
        let known = [
            (1.0, [0.994_931, 0.995_492, 0.995_133]),
            (5.0, [0.877_822, 0.890_325, 0.882_295]),
            (7.0, [0.769_149, 0.790_828, 0.776_856]),
            (17.0, [0.058_525, 0.069_280, 0.062_107]),
            (19.0, [-0.052_365, -0.064_772, -0.056_410]),
        ];
        for (n, [all, three, five]) in known {
            near(slant(3).factor(2.0 * n), all);
            near(slant(3).factor_of_slices(2.0 * n), three);
            near(slant(5).factor_of_slices(2.0 * n), five);
        }
        near(Slant::NONE.factor_of_slices(7.0), 1.0);
    }

    /// 12 slots and 10 poles: 60 waves in a turn, all gone at 6 degrees.
    #[test]
    fn a_whole_wave_of_slant_ends_the_cogging() {
        let of = |i: usize, k: f64| (k * TAU * i as f64 / 12.0).sin();
        let values: Vec<f64> = (0..12).map(|i| of(i, 1.0) + 0.3 * of(i, 2.0)).collect();
        let whole = Slant {
            angle: TAU / 60.0,
            slices: 3,
        };
        let left = whole.mean_of(&values, 60.0);
        assert!(left.iter().all(|v| v.abs() < 1e-12), "{left:?}");
        let half = Slant {
            angle: TAU / 120.0,
            slices: 3,
        };
        let left = half.mean_of(&values, 60.0);
        for (i, v) in left.iter().enumerate() {
            // sin(x)/x at a quarter turn; the second wave is gone.
            assert!((v - of(i, 1.0) * 2.0 / std::f64::consts::PI).abs() < 1e-12);
        }
        assert_eq!(Slant::NONE.mean_of(&values, 60.0), values);
    }
}
