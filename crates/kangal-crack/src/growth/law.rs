// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a crack grows with each cycle.

use crate::error::CrackError;

/// mm of growth per cycle over the range of K (MPa·√mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rate {
    /// `factor range^exponent` (Paris and Erdogan 1963). With `ratio_weight`
    /// g the range counts `1 / (1 - R)^(1 - g)` times at a load ratio R above
    /// 0 (Walker 1970): `factor` then holds for a ratio of 0.
    Paris {
        factor: f64,
        exponent: f64,
        ratio_weight: Option<f64>,
    },
    /// `factor range^exponent / ((1 - R) toughness - range)` (Forman, Kearney
    /// and Engle 1967): faster near the toughness.
    Forman {
        factor: f64,
        exponent: f64,
        toughness: f64,
    },
}

/// The range (MPa·√mm) below which nothing grows: `at_zero` for ratios up to
/// 0, `least` from 0.5 on, straight between.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Threshold {
    pub at_zero: f64,
    pub least: f64,
}

impl Threshold {
    pub fn at(&self, ratio: f64) -> f64 {
        let share = (1.0 - 2.0 * ratio).clamp(0.0, 1.0);
        self.least + (self.at_zero - self.least) * share
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Law {
    pub rate: Rate,
    pub threshold: Threshold,
    /// The part of a cycle that presses the crack shut counts too, as beside
    /// a weld, whose own stresses hold it open.
    pub counts_closing: bool,
}

/// `MPa·√m` in `MPa·√mm`.
const ROOT_OF_METRE: f64 = 31.622_776_601_683_793;

impl Law {
    /// Paris' law as tables print it: metres per cycle over `MPa·√m`.
    pub fn paris(factor: f64, exponent: f64) -> Law {
        Law {
            rate: Rate::Paris {
                factor: Law::factor_from_metres(factor, exponent),
                exponent,
                ratio_weight: None,
            },
            threshold: Threshold::default(),
            counts_closing: false,
        }
    }

    /// The factor for mm and `MPa·√mm` of one for metres and `MPa·√m`.
    pub fn factor_from_metres(factor: f64, exponent: f64) -> f64 {
        1e3 * factor / ROOT_OF_METRE.powf(exponent)
    }

    pub fn check(&self) -> Result<(), CrackError> {
        let sound = |v: f64| v.is_finite() && v > 0.0;
        let (factor, exponent, rest) = match self.rate {
            Rate::Paris {
                factor,
                exponent,
                ratio_weight,
            } => {
                let weight = ratio_weight.is_none_or(|g| (0.0..=1.0).contains(&g));
                (factor, exponent, weight)
            }
            Rate::Forman {
                factor,
                exponent,
                toughness,
            } => (factor, exponent, sound(toughness)),
        };
        let t = self.threshold;
        let threshold = t.least >= 0.0 && t.at_zero >= t.least && t.at_zero.is_finite();
        if sound(factor) && sound(exponent) && rest && threshold {
            Ok(())
        } else {
            Err(CrackError::Input("the values of crack growth"))
        }
    }

    /// The range that counts of a cycle up to `most` with the lowest K over
    /// the highest `ratio`.
    pub fn range(&self, most: f64, ratio: f64) -> f64 {
        let lowest = if self.counts_closing {
            ratio
        } else {
            ratio.max(0.0)
        };
        most.max(0.0) * (1.0 - lowest)
    }

    /// mm of growth in one such cycle.
    pub fn growth(&self, most: f64, ratio: f64) -> f64 {
        let range = self.range(most, ratio);
        if range <= 0.0 || range <= self.threshold.at(ratio) {
            return 0.0;
        }
        let open = ratio.max(0.0);
        match self.rate {
            Rate::Paris {
                factor,
                exponent,
                ratio_weight,
            } => {
                let more = ratio_weight.map_or(1.0, |g| (1.0 - open).powf(g - 1.0));
                factor * (more * range).powf(exponent)
            }
            Rate::Forman {
                factor,
                exponent,
                toughness,
            } => {
                let left = (1.0 - open) * toughness - range;
                match left > 0.0 {
                    true => factor * range.powf(exponent) / left,
                    false => f64::INFINITY,
                }
            }
        }
    }
}
