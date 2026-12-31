// SPDX-License-Identifier: AGPL-3.0-or-later
//! A liquid of a flow whose viscosity follows how fast it is sheared
//! (docs/design/fluids-that-change.md).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShearLaw {
    /// Stress = yield stress + factor · rate^exponent: pastes, slurries, drilling mud, food.
    #[default]
    Powers,
    /// From the viscosity at rest down (Cross): melts of plastics.
    Melt,
    /// From the viscosity at rest to a lower one (Carreau): solutions, paint, blood.
    Between,
}

impl ShearLaw {
    pub const ALL: [ShearLaw; 3] = [ShearLaw::Powers, ShearLaw::Melt, ShearLaw::Between];
}

/// The law and its numbers, in SI units; those the law does not ask for only wait.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlowShear {
    pub law: ShearLaw,
    /// Of all three.
    pub exponent: f64,
    /// Of `Powers`: Pa sⁿ and Pa, and the rate, 1/s, below which it gets no thicker.
    pub factor: f64,
    pub yields: f64,
    pub slowest: f64,
    /// Of the others: Pa s.
    pub rest: f64,
    /// Of `Melt`: the stress at which it is half as thick, Pa.
    pub limit: f64,
    /// Of `Between`: Pa s, and the time over which it answers, s.
    pub fast: f64,
    pub time: f64,
    /// With heat: over so many K warmer it is half as thick; 0: warmth changes nothing.
    pub halves: f64,
}

impl Default for FlowShear {
    fn default() -> FlowShear {
        FlowShear::USUAL
    }
}

impl FlowShear {
    pub const USUAL: FlowShear = FlowShear {
        law: ShearLaw::Powers,
        exponent: 0.5,
        factor: 1.0,
        yields: 0.0,
        slowest: 0.01,
        rest: 1000.0,
        limit: 25_000.0,
        fast: 0.001,
        time: 1.0,
        halves: 0.0,
    };

    /// Least and most of the exponent.
    pub fn exponents(self) -> [f64; 2] {
        match self.law {
            ShearLaw::Powers => [0.1, 2.0],
            _ => [0.0, 1.0],
        }
    }

    pub fn is_usable(&self) -> bool {
        let above = [self.factor, self.slowest, self.rest, self.limit, self.time];
        let not_below = [self.yields, self.fast, self.halves];
        let [least, most] = self.exponents();
        above.iter().all(|v| v.is_finite() && *v > 0.0)
            && not_below.iter().all(|v| v.is_finite() && *v >= 0.0)
            && (least..=most).contains(&self.exponent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exponent_fits_its_law() {
        let mut own = FlowShear {
            exponent: 1.4,
            ..FlowShear::USUAL
        };
        assert!(own.is_usable());
        own.law = ShearLaw::Melt;
        assert!(!own.is_usable());
        own.exponent = 0.0;
        assert!(own.is_usable());
        own.limit = 0.0;
        assert!(!own.is_usable());
    }
}
