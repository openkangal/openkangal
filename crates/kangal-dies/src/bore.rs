// SPDX-License-Identifier: AGPL-3.0-or-later
//! Long channels of one section: what flows under a slope of the pressure.
//!
//! In a round bore the stress is `slope r / 2`, between two plates `slope` times
//! the distance from the middle. Summed over the section the flow of any law is
//! `Q = (π R³ / 3) (g - ∫ (τ/τw)³ dg)` and `Q = (w h² / 4) (g - ∫ (τ/τw)² dg)`
//! with the rate `g` at the wall, both integrals over all rates up to it.

use crate::root::meet;
use crate::{positive, section, DieError};
use kangal_flow::Shear;
use std::f64::consts::PI;

/// Of the integral; even.
const PIECES: usize = 600;

/// The section of a channel, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bore {
    Round {
        across: f64,
    },
    /// Its short walls are not counted: for a width of ten heights and more.
    Slot {
        wide: f64,
        high: f64,
    },
    Rectangle {
        wide: f64,
        high: f64,
    },
}

/// What a flow costs in a channel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loss {
    /// MPa/mm.
    pub slope: f64,
    /// mm³/s.
    pub flow: f64,
    /// 1/s, where it is sheared the fastest.
    pub rate: f64,
    /// MPa, there.
    pub stress: f64,
}

impl Bore {
    pub fn area(self) -> f64 {
        match self {
            Bore::Round { across } => 0.25 * PI * across * across,
            Bore::Slot { wide, high } | Bore::Rectangle { wide, high } => wide * high,
        }
    }

    /// Half of the bore, or half of the shorter side.
    fn half(self) -> f64 {
        match self {
            Bore::Round { across } => 0.5 * across,
            Bore::Slot { high, .. } => 0.5 * high,
            Bore::Rectangle { wide, high } => 0.5 * high.min(wide),
        }
    }

    pub(crate) fn check(self) -> Result<(), DieError> {
        match self {
            Bore::Round { across } => positive(across, "the bore").map(|_| ()),
            Bore::Slot { wide, high } | Bore::Rectangle { wide, high } => {
                positive(wide, "the width")?;
                positive(high, "the height").map(|_| ())
            }
        }
    }

    /// The rate at the wall if the liquid were a plain one, 1/s.
    pub(crate) fn plain_rate(self, flow: f64) -> f64 {
        let part = match self {
            Bore::Round { .. } => 4.0,
            _ => 3.0,
        };
        part * flow / (self.area() * self.half())
    }

    /// With this rate at the wall of a round bore or a slot.
    fn at_rate(self, law: &Shear, rate: f64) -> Loss {
        let stress = law.viscosity(rate) * rate;
        let power = match self {
            Bore::Round { .. } => 3,
            _ => 2,
        };
        // The rate goes with the fourth power of the way, by the rule of Simpson.
        let part = |i: usize| {
            let s = i as f64 / PIECES as f64;
            let g = rate * s.powi(4);
            let of = match i {
                0 => 0.0,
                _ => (law.viscosity(g) * g / stress).powi(power) * 4.0 * s.powi(3),
            };
            of * match i {
                0 | PIECES => 1.0,
                i if i % 2 == 1 => 4.0,
                _ => 2.0,
            }
        };
        let slower = (0..=PIECES).map(part).sum::<f64>() * rate / (3 * PIECES) as f64;
        let half = self.half();
        let (flow, slope) = match self {
            Bore::Round { .. } => (PI * half.powi(3) / 3.0, 2.0 * stress / half),
            _ => (0.5 * self.area() * half, stress / half),
        };
        Loss {
            slope,
            flow: flow * (rate - slower),
            rate,
            stress,
        }
    }

    /// What `flow` mm³/s costs.
    pub fn loss(self, law: &Shear, flow: f64) -> Result<Loss, DieError> {
        self.check()?;
        positive(flow, "the flow")?;
        if let Bore::Rectangle { wide, high } = self {
            return section::with_flow(law, [wide, high], flow);
        }
        let first = self.plain_rate(flow);
        let rate = meet("the shear at the wall", flow, first, |g| {
            Ok(self.at_rate(law, g).flow)
        })?;
        Ok(self.at_rate(law, rate))
    }

    /// What flows under `slope` MPa/mm.
    pub fn under(self, law: &Shear, slope: f64) -> Result<Loss, DieError> {
        self.check()?;
        positive(slope, "the pressure")?;
        if let Bore::Rectangle { wide, high } = self {
            return section::under_slope(law, [wide, high], slope);
        }
        let stress = match self {
            Bore::Round { .. } => 0.5 * slope * self.half(),
            _ => slope * self.half(),
        };
        Ok(self.at_rate(law, law.rate_under(stress)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MELT: Shear = Shear::Power {
        yields: 0.0,
        factor: 0.02,
        exponent: 0.4,
        most: f64::INFINITY,
    };

    /// Closed forms of the law of powers.
    #[test]
    fn slot_and_bore_lose_what_the_formulas_say() {
        let slot = Bore::Slot {
            wide: 200.0,
            high: 1.5,
        };
        let loss = slot.loss(&MELT, 2e4).unwrap();
        assert!((40.0 * loss.slope - 11.717_979).abs() < 1e-5, "{loss:?}");
        let round = Bore::Round { across: 10.0 };
        let loss = round.loss(&MELT, 2e4).unwrap();
        assert!((60.0 * loss.slope - 4.572_717).abs() < 1e-5, "{loss:?}");
        // And back.
        let back = round.under(&MELT, loss.slope).unwrap();
        assert!((back.flow / 2e4 - 1.0).abs() < 1e-6, "{back:?}");
    }

    /// A body with a yield stress in a round bore (Buckingham and Reiner).
    #[test]
    fn a_paste_flows_as_the_formula_says() {
        let paste = Shear::Power {
            yields: 0.01,
            factor: 0.002,
            exponent: 1.0,
            most: f64::INFINITY,
        };
        let round = Bore::Round { across: 10.0 };
        let slope = 2.0 * 0.03 / 5.0;
        let all = round.under(&paste, slope).unwrap();
        assert!((all.flow - 824.183_258).abs() < 1e-3, "{all:?}");
        assert!((all.rate - 10.0).abs() < 1e-6);
        let none = round.under(&paste, 0.2 * slope).unwrap();
        assert!(none.flow < 1e-6, "{none:?}");
    }

    /// A melt that hardly thins yet flows as a plain liquid.
    #[test]
    fn a_slow_melt_is_a_plain_liquid() {
        let melt = Shear::Melt {
            rest: 0.001,
            limit: 0.03,
            exponent: 0.3,
        };
        let round = Bore::Round { across: 10.0 };
        let loss = round.loss(&melt, 1e-3).unwrap();
        let plain = 8.0 * 0.001 * 1e-3 / (PI * 5f64.powi(4));
        assert!((loss.slope / plain - 1.0).abs() < 1e-3, "{loss:?} {plain}");
    }

    #[test]
    fn what_cannot_be_is_refused() {
        let none = Bore::Round { across: 0.0 };
        assert!(none.loss(&MELT, 1.0).is_err());
        let round = Bore::Round { across: 1.0 };
        assert!(round.loss(&MELT, -1.0).is_err());
        assert!(round.under(&MELT, f64::NAN).is_err());
    }
}
