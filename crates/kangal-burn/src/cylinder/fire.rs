// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much of the fuel has burnt at each angle: a curve that is put in, not found. It is that
//! of I. Wiebe as F. Alam and C. Depcik, 2021, equation 1, print it, divided by its own end so
//! that all is burnt then.

use crate::BurnError;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fire {
    /// Where it begins and how long it lasts, rad.
    pub from: f64,
    pub lasts: f64,
    /// `a` and `m` of `1 - exp(-a y^(m+1))`: 5 and 2 for gas and petrol lit by a spark.
    pub bend: [f64; 2],
    /// A second fire of the same bend: its share, where it begins and how long it lasts.
    pub second: Option<[f64; 3]>,
}

impl Fire {
    pub fn check(&self) -> Result<(), BurnError> {
        let [a, m] = self.bend;
        let second = self.second.is_none_or(|[share, from, lasts]| {
            (0.0..=1.0).contains(&share) && from.is_finite() && lasts > 0.0
        });
        let good = self.from.is_finite() && self.lasts > 0.0 && a > 0.0 && m >= 0.0 && second;
        match good && (self.lasts + a + m).is_finite() {
            true => Ok(()),
            false => Err(BurnError::BadInput("the course of the fire")),
        }
    }

    fn one(&self, angle: f64, from: f64, lasts: f64) -> f64 {
        let [a, m] = self.bend;
        let part = ((angle - from) / lasts).clamp(0.0, 1.0);
        (-a * part.powf(m + 1.0)).exp_m1() / (-a).exp_m1()
    }

    /// The share of the fuel that has burnt, 0 to 1.
    pub fn burnt(&self, angle: f64) -> f64 {
        let first = self.one(angle, self.from, self.lasts);
        match self.second {
            None => first,
            Some([share, from, lasts]) => {
                (1.0 - share) * first + share * self.one(angle, from, lasts)
            }
        }
    }

    /// Where a fire begins or ends: a step has to end there.
    pub fn bends(&self) -> Vec<f64> {
        let first = [self.from, self.from + self.lasts];
        let second = self.second.map(|[_, from, lasts]| [from, from + lasts]);
        first
            .into_iter()
            .chain(second.into_iter().flatten())
            .collect()
    }

    /// The first and the last of them.
    pub fn lasts_from_to(&self) -> [f64; 2] {
        let all = self.bends();
        let least = all.iter().copied().fold(f64::INFINITY, f64::min);
        [least, all.iter().copied().fold(f64::NEG_INFINITY, f64::max)]
    }
}
