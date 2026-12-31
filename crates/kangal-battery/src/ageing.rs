// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much of its capacity a cell loses with the years and with use, by
//! laws fitted to published measurements. Each holds for one make of cell
//! and for what was measured; another make can lose twice or half as much.

use crate::error::BatteryError;
use crate::ZERO;

/// Days in a year.
pub const YEAR: f64 = 365.25;

/// Whose law.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Law {
    /// A cell with nickel, manganese and cobalt, 2.05 Ah: J. Schmalstieg et
    /// al., J. Power Sources 257 (2014) 325. Rest and use.
    Nickel,
    /// A cell with iron phosphate: E. Sarasketa-Zabala et al., as given in
    /// Appl. Sci. 10 (2020) 5330. Rest alone: use is not in it.
    IronAtRest,
}

/// How a cell is kept and used.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Use {
    /// K.
    pub kelvin: f64,
    /// While it rests: its open voltage, V, and its charge from 0 to 1.
    pub voltage: f64,
    pub charge: f64,
    /// The part of the capacity each round takes, 0 to 1; its open voltage
    /// in the middle of that, V; rounds a day.
    pub depth: f64,
    pub middle: f64,
    pub rounds: f64,
}

/// The parts of the capacity lost, 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lost {
    pub at_rest: f64,
    pub in_use: f64,
}

impl Lost {
    /// What is left of the capacity.
    pub fn left(&self) -> f64 {
        1.0 - self.at_rest - self.in_use
    }
}

/// The Ah a round of the measured cell takes out and puts in, for each part
/// of its capacity.
const MEASURED_ROUND: f64 = 2.0 * 2.05;

impl Law {
    /// The losses after `days`.
    pub fn lost(self, by: &Use, days: f64) -> Result<Lost, BatteryError> {
        let u = by;
        let sound = [
            u.kelvin, u.voltage, u.charge, u.depth, u.middle, u.rounds, days,
        ];
        let part = |v: f64| (0.0..=1.0).contains(&v);
        if !sound.iter().all(|v| v.is_finite() && *v >= 0.0)
            || !part(u.charge)
            || !part(u.depth)
            || !(u.kelvin > 0.0)
        {
            return BatteryError::input(
                "a charge and a depth are parts of the capacity from 0 to 1",
            );
        }
        Ok(match self {
            Law::Nickel => {
                // Below 3.15 V the fit would give a gain.
                let rest = (7.543 * u.voltage - 23.75).max(0.0) * 1e6 * (-6976.0 / u.kelvin).exp();
                let used = 7.348e-3 * (u.middle - 3.667).powi(2) + 7.6e-4 + 4.081e-3 * u.depth;
                // For a cell of another size: as many rounds, not as many Ah.
                let through = MEASURED_ROUND * u.depth * u.rounds * days;
                Lost {
                    at_rest: rest * days.powf(0.75),
                    in_use: used * through.sqrt(),
                }
            }
            Law::IronAtRest => Lost {
                at_rest: 1654.0 * u.charge.exp() * (-4148.0 / u.kelvin).exp() * days.sqrt(),
                in_use: 0.0,
            },
        })
    }

    /// The days until only `left` of the capacity is there; `None`: more
    /// than `most` days.
    pub fn days_until(self, by: &Use, left: f64, most: f64) -> Result<Option<f64>, BatteryError> {
        if self.lost(by, most)?.left() > left {
            return Ok(None);
        }
        let (mut low, mut high) = (0.0, most);
        for _ in 0..80 {
            let middle = 0.5 * (low + high);
            if self.lost(by, middle)?.left() > left {
                low = middle;
            } else {
                high = middle;
            }
        }
        Ok(Some(0.5 * (low + high)))
    }

    /// Where `by` lies outside what the law was fitted to, in words.
    pub fn outside(self, by: &Use) -> Vec<String> {
        let mut out = Vec::new();
        let warmth = by.kelvin - ZERO;
        match self {
            Law::Nickel => {
                if !(35.0..=50.0).contains(&warmth) {
                    out.push(format!(
                        "The cells were kept at 35 °C to 50 °C; {warmth:.0} °C is reckoned on \
                         from there."
                    ));
                }
                if by.rounds > 0.0 && warmth < 20.0 {
                    out.push(
                        "Use was measured in the warm. In the cold charging can plate lithium, \
                         which takes much more than this law says."
                            .into(),
                    );
                }
            }
            Law::IronAtRest => {
                if by.rounds > 0.0 {
                    out.push(
                        "What use takes is not in this law: the real loss is larger than shown."
                            .into(),
                    );
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nickel_law_as_it_is_printed() {
        let u = Use {
            kelvin: 323.15,
            voltage: 4.0,
            charge: 0.9,
            depth: 0.5,
            middle: 3.667,
            rounds: 0.0,
        };
        let rest = Law::Nickel.lost(&u, 100.0).unwrap();
        let by_hand = (7.543 * 4.0 - 23.75) * 1e6 * (-6976.0f64 / 323.15).exp() * 100f64.powf(0.75);
        assert!((rest.at_rest - by_hand).abs() < 1e-12 && rest.in_use == 0.0);
        assert!((0.05..0.12).contains(&rest.at_rest), "{}", rest.at_rest);
        // 1000 rounds of half the capacity: 2050 Ah.
        let used = Law::Nickel.lost(&Use { rounds: 10.0, ..u }, 100.0).unwrap();
        let by_hand = (7.6e-4 + 0.5 * 4.081e-3) * 2050f64.sqrt();
        assert!((used.in_use - by_hand).abs() < 1e-12);
        let days = Law::Nickel.days_until(&u, 0.8, 1e5).unwrap().unwrap();
        assert!((Law::Nickel.lost(&u, days).unwrap().left() - 0.8).abs() < 1e-9);
        // Warmer and fuller costs more.
        let cool = Use {
            kelvin: 298.15,
            ..u
        };
        assert!(Law::Nickel.lost(&cool, 100.0).unwrap().at_rest < 0.3 * rest.at_rest);
        assert_eq!(Law::Nickel.outside(&cool).len(), 1);
        assert!(Law::Nickel.outside(&u).is_empty());
    }

    #[test]
    fn iron_at_rest() {
        let u = Use {
            kelvin: 298.15,
            voltage: 3.3,
            charge: 0.5,
            depth: 0.5,
            middle: 3.3,
            rounds: 1.0,
        };
        let year = Law::IronAtRest.lost(&u, YEAR).unwrap();
        assert!((0.02..0.08).contains(&year.at_rest), "{}", year.at_rest);
        assert_eq!(Law::IronAtRest.outside(&u).len(), 1);
    }
}
