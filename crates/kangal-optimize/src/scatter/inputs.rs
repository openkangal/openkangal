// SPDX-License-Identifier: AGPL-3.0-or-later
//! How an input scatters. Every law is reached from a number of the normal
//! distribution with mean 0 and spread 1 (Rosenblatt's transformation of
//! independent inputs), so that far ends keep their digits.

use crate::normal::above;

#[derive(Clone, Debug, PartialEq)]
pub enum Law {
    /// Each value between the two is as likely as any other.
    Even {
        low: f64,
        high: f64,
    },
    Normal {
        mean: f64,
        spread: f64,
    },
    /// Never below 0, with a longer upper end: its logarithm is normal.
    Skewed {
        mean: f64,
        spread: f64,
    },
    /// The weakest of many places decides (Weibull 1951): 63 % lie below
    /// `scale`; the larger `shape`, the closer they are together.
    WeakestLink {
        shape: f64,
        scale: f64,
    },
    /// It does not scatter.
    Fixed(f64),
    /// Measured values, straight between neighbours. Nothing lies outside
    /// them.
    Measured(Vec<f64>),
}

impl Law {
    /// Can it be drawn from?
    pub fn is_usable(&self) -> bool {
        let sound = |all: &[f64]| all.iter().all(|v| v.is_finite());
        match self {
            Law::Even { low, high } => sound(&[*low, *high]) && low < high,
            Law::Normal { mean, spread } => sound(&[*mean, *spread]) && *spread > 0.0,
            Law::Skewed { mean, spread } => {
                sound(&[*mean, *spread]) && *mean > 0.0 && *spread > 0.0
            }
            Law::WeakestLink { shape, scale } => {
                sound(&[*shape, *scale]) && *shape > 0.0 && *scale > 0.0
            }
            Law::Fixed(v) => v.is_finite(),
            Law::Measured(all) => sound(all) && all.len() > 1 && all.iter().any(|v| *v != all[0]),
        }
    }

    /// The value with as much below it as lies below `z` in the normal
    /// distribution.
    pub fn at(&self, z: f64) -> f64 {
        match self {
            Law::Even { low, high } => low + (high - low) * above(-z),
            Law::Normal { mean, spread } => mean + spread * z,
            Law::Skewed { mean, spread } => {
                let square = (spread / mean).powi(2).ln_1p();
                (mean.ln() - 0.5 * square + square.sqrt() * z).exp()
            }
            Law::WeakestLink { shape, scale } => {
                // Low down the logarithm of what is above has no digits.
                let hazard = match z < 0.0 {
                    true => -(-above(-z)).ln_1p(),
                    false => -above(z).ln(),
                };
                scale * hazard.powf(1.0 / shape)
            }
            Law::Fixed(v) => *v,
            Law::Measured(all) => {
                let mut all = all.clone();
                all.sort_by(f64::total_cmp);
                let place = above(-z) * (all.len() - 1) as f64;
                let n = (place as usize).min(all.len() - 2);
                all[n] + (place - n as f64) * (all[n + 1] - all[n])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_laws_have_their_known_values() {
        // One spread above the mean lie 84.134 % of a normal distribution.
        let part = 0.841_344_746;
        let even = Law::Even {
            low: 10.0,
            high: 20.0,
        };
        assert!((even.at(1.0) - (10.0 + 10.0 * part)).abs() < 1e-7);
        let link = Law::WeakestLink {
            shape: 2.0,
            scale: 5.0,
        };
        let known = 5.0 * (-(1.0f64 - part).ln()).sqrt();
        assert!((link.at(1.0) - known).abs() < 1e-7);
        let low = 5.0 * (-(part.ln())).sqrt();
        assert!((link.at(-1.0) - low).abs() < 1e-7);
        // The middle of a skewed one is mean / sqrt(1 + (spread / mean)²).
        let skewed = Law::Skewed {
            mean: 100.0,
            spread: 50.0,
        };
        assert!((skewed.at(0.0) - 100.0 / 1.25f64.sqrt()).abs() < 1e-9);
        let seen = Law::Measured(vec![3.0, 1.0, 2.0]);
        assert!((seen.at(0.0) - 2.0).abs() < 1e-12);
        assert!(seen.at(9.0) <= 3.0 && seen.at(-9.0) >= 1.0);
        assert!(!Law::Measured(vec![1.0, 1.0]).is_usable());
    }
}
