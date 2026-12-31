// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pulse a wave starts with. Its sum over time is 0 or next to it, so that no charge
//! stays where it starts.

use std::f64::consts::{PI, SQRT_2, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pulse {
    /// A swinging one for a narrow band: a tenth of it is left at the ends of the band.
    Swinging { middle: f64, wide: f64 },
    /// One stroke up and one down, strongest at the highest frequency of the band.
    Stroke { wide: f64 },
}

impl Pulse {
    /// For a band, Hz.
    pub fn over([from, to]: [f64; 2]) -> Pulse {
        let middle = 0.5 * (from + to);
        let half = (0.5 * (to - from)).max(0.05 * middle);
        match middle > 2.0 * half {
            true => Pulse::Swinging {
                middle,
                wide: 0.483 / half,
            },
            false => Pulse::Stroke {
                wide: 1.0 / (SQRT_2 * PI * to),
            },
        }
    }

    /// Its middle, s.
    pub fn at(&self) -> f64 {
        match self {
            Pulse::Swinging { wide, .. } => 4.0 * wide,
            Pulse::Stroke { wide } => 5.0 * wide,
        }
    }

    pub fn value(&self, t: f64) -> f64 {
        let late = t - self.at();
        match self {
            Pulse::Swinging { middle, wide } => {
                (-(late / wide).powi(2)).exp() * (TAU * middle * late).cos()
            }
            Pulse::Stroke { wide } => {
                let x = late / wide;
                -2.0 * x * (-x * x).exp()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulses_begin_and_end_at_nothing_and_leave_no_charge() {
        for band in [[4e9, 6e9], [0.1e9, 10e9], [2e9, 2e9]] {
            let p = Pulse::over(band);
            let dt = 0.01 / band[1];
            let steps = (2.0 * p.at() / dt) as usize;
            let all: Vec<f64> = (0..steps).map(|i| p.value(i as f64 * dt)).collect();
            assert!(all[0].abs() < 1e-6 && all[steps - 1].abs() < 1e-6);
            let sum: f64 = all.iter().sum::<f64>() * dt;
            let size: f64 = all.iter().map(|v| v.abs()).sum::<f64>() * dt;
            assert!(sum.abs() < 2e-3 * size, "{band:?}: {sum:e} of {size:e}");
        }
    }
}
