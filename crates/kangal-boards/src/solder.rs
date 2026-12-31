// SPDX-License-Identifier: AGPL-3.0-or-later
//! The life of solder joints over cycles of temperature (docs/design/boards.md,
//! "Solder"): a part and its board grow by different amounts and shear the
//! solder between them.

use crate::error::{bad, BoardError};
use std::f64::consts::LN_2;

/// Solders with published values, after Engelmaier (2009), table 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alloy {
    /// Tin and lead near the eutectic.
    TinLead,
    /// Tin with 3 to 4 % silver and 0.5 % copper.
    Sac305,
    Sac205,
    Sac105,
    TinSilver,
}

/// Of a solder: its ductility in fatigue and what its exponent is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Law {
    pub ductility: f64,
    /// `1/m = c[0] + c[1] T + c[2] ln(1 + t0 / dwell)`, T in °C.
    pub c: [f64; 3],
    /// `t0`, minutes.
    pub settles: f64,
}

impl Alloy {
    pub const ALL: [Alloy; 5] = [
        Alloy::TinLead,
        Alloy::Sac305,
        Alloy::Sac205,
        Alloy::Sac105,
        Alloy::TinSilver,
    ];

    pub fn law(self) -> Law {
        let sac = |ductility| Law {
            ductility,
            c: [0.480, 9.3e-4, -1.92e-2],
            settles: 500.0,
        };
        match self {
            Alloy::TinLead => Law {
                ductility: 0.325,
                c: [0.442, 6.0e-4, -1.74e-2],
                settles: 360.0,
            },
            Alloy::Sac305 => sac(0.425),
            Alloy::Sac205 => sac(0.250),
            Alloy::Sac105 => sac(0.225),
            Alloy::TinSilver => Law {
                ductility: 0.275,
                c: [0.430, 6.3e-4, -1.82e-2],
                settles: 400.0,
            },
        }
    }

    /// Not only tin and lead.
    pub fn is_lead_free(self) -> bool {
        self != Alloy::TinLead
    }
}

/// How a part is joined to the board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Joint {
    /// Balls or pads: the solder takes the whole difference. Its height, mm.
    Leadless { height: f64 },
    /// Leads that bend. Their stiffness, N/mm, across the outermost joint; the
    /// area, mm², and the height, mm, of the solder under one.
    Leaded {
        stiffness: f64,
        area: f64,
        height: f64,
    },
}

/// The stress against which Engelmaier's formula counts leads, MPa: 200 psi.
const LEAD_STRESS: f64 = 1.378_951_4;

/// The temperatures of the part and of the board at both ends of a cycle, °C.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cycle {
    pub part: [f64; 2],
    pub board: [f64; 2],
    /// The mean time at an end, minutes.
    pub dwell: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Soldered {
    pub alloy: Alloy,
    pub joint: Joint,
    /// From the middle of the part to its outermost joint, mm.
    pub reach: f64,
    /// Expansion of the part and of the board along itself, 1/K.
    pub part: f64,
    pub board: f64,
    /// What the formula is multiplied by for all it does not know; 1 as
    /// published.
    pub factor: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Life {
    /// The shear strain of a cycle, or what stands for it with leads.
    pub strain: f64,
    /// The exponent `m`.
    pub exponent: f64,
    /// Cycles after which half of the joints have failed.
    pub half: f64,
}

impl Soldered {
    pub fn life(&self, c: &Cycle) -> Result<Life, BoardError> {
        let above = |v: f64| v > 0.0 && v.is_finite();
        let sizes = match self.joint {
            Joint::Leadless { height } => above(height),
            Joint::Leaded {
                stiffness,
                area,
                height,
            } => above(stiffness) && above(area) && above(height),
        };
        if !(sizes && above(self.reach) && above(c.dwell) && above(self.factor)) {
            return Err(bad("the sizes of the solder joint"));
        }
        let grows = |k: f64, t: [f64; 2]| k * (t[1] - t[0]);
        let apart = self.reach * (grows(self.part, c.part) - grows(self.board, c.board)).abs();
        let strain = self.factor
            * match self.joint {
                Joint::Leadless { height } => apart / height,
                Joint::Leaded {
                    stiffness,
                    area,
                    height,
                } => stiffness * apart * apart / (LEAD_STRESS * area * height),
            };
        let law = self.alloy.law();
        let mean = (c.part.iter().chain(&c.board).sum::<f64>()) / 4.0;
        let slope = law.c[0] + law.c[1] * mean + law.c[2] * (law.settles / c.dwell).ln_1p();
        // Also for temperatures that are no numbers.
        if !(slope > 0.0 && strain.is_finite()) {
            return Err(bad("the cycle is outside what the solder formula covers"));
        }
        let exponent = slope.recip();
        Ok(Life {
            strain,
            exponent,
            half: 0.5 * (2.0 * law.ductility / strain).powf(exponent),
        })
    }
}

/// Cycles after which the part `failed` of the joints has failed when half of
/// them have after `half` cycles and lives scatter with the Weibull slope
/// `scatter`.
pub fn until(half: f64, failed: f64, scatter: f64) -> f64 {
    half * (-(-failed).ln_1p() / LN_2).powf(scatter.recip())
}

/// Published values for carrying a test over to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    /// Norris and Landzberg (1969), tin and lead.
    TinLead,
    /// Pan and others (2005), tin, silver and copper; counts the time at the
    /// hot end instead of the frequency.
    PanSac,
    /// Vasudevan and Fan (2008), tin, silver and copper.
    VasudevanSac,
    /// Osterman (2018), fitted to many tests of tin with 3 % silver and 0.5 %
    /// copper; counts the mean temperature instead of the highest.
    OstermanSac,
}

/// Cycles of a test or of use as the transfer sees them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    /// °C.
    pub low: f64,
    pub high: f64,
    pub per_day: f64,
    /// Minutes at the hot end.
    pub dwell: f64,
}

impl Transfer {
    pub const ALL: [Transfer; 4] = [
        Transfer::TinLead,
        Transfer::PanSac,
        Transfer::VasudevanSac,
        Transfer::OstermanSac,
    ];

    /// How many cycles of `used` one of `tested` is worth.
    pub fn factor(self, tested: &Swing, used: &Swing) -> Result<f64, BoardError> {
        let good = |s: &Swing| {
            let kelvin = s.low + 273.15;
            let finite = [s.high, s.per_day, s.dwell].iter().all(|v| v.is_finite());
            finite && kelvin > 0.0 && s.high > s.low && s.per_day > 0.0 && s.dwell > 0.0
        };
        if !(good(tested) && good(used)) {
            return Err(bad("the cycles of the test and of the use"));
        }
        let [n, m, over] = match self {
            Transfer::TinLead => [1.9, 1.0 / 3.0, 1414.0],
            Transfer::PanSac => [2.65, 0.136, 2185.0],
            Transfer::VasudevanSac => [1.9, 0.33, 1414.0],
            Transfer::OstermanSac => [2.728, 0.345, 1602.0],
        };
        let wide = (tested.high - tested.low) / (used.high - used.low);
        let slow = match self {
            Transfer::PanSac => tested.dwell / used.dwell,
            _ => used.per_day / tested.per_day,
        };
        let kelvin = |s: &Swing| {
            273.15
                + match self {
                    Transfer::OstermanSac => 0.5 * (s.low + s.high),
                    _ => s.high,
                }
        };
        let warm = over * (kelvin(used).recip() - kelvin(tested).recip());
        Ok(wide.powf(n) * slow.powf(m) * warm.exp())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chip(alloy: Alloy) -> Soldered {
        Soldered {
            alloy,
            joint: Joint::Leadless { height: 0.1 },
            reach: 5.0,
            part: 7e-6,
            board: 17e-6,
            factor: 1.0,
        }
    }

    const TEST: Cycle = Cycle {
        part: [0.0, 100.0],
        board: [0.0, 100.0],
        dwell: 10.0,
    };

    /// By hand for tin and lead: strain 5 · 10e-6 · 100 / 0.1 = 0.05;
    /// 1/m = 0.442 + 0.03 - 0.0174 ln 37 = 0.40917; N = ½ (0.65 / 0.05)^2.444.
    #[test]
    fn a_ceramic_part_on_a_board() {
        let l = chip(Alloy::TinLead).life(&TEST).unwrap();
        assert!((l.strain - 0.05).abs() < 1e-12);
        let slope = 0.442 + 0.03 - 0.0174 * 37f64.ln();
        assert!((l.exponent - 1.0 / slope).abs() < 1e-12);
        assert!((l.half - 0.5 * 13f64.powf(1.0 / slope)).abs() < 1e-9);
        // More silver lives longer, as the paper says.
        let half = |a: Alloy| chip(a).life(&TEST).unwrap().half;
        assert!(half(Alloy::Sac305) > half(Alloy::Sac205));
        assert!(half(Alloy::Sac205) > half(Alloy::Sac105));
        // Longer at the ends: more creep, a shorter life.
        let slow = Cycle {
            dwell: 600.0,
            ..TEST
        };
        assert!(chip(Alloy::Sac305).life(&slow).unwrap().half < half(Alloy::Sac305));
    }

    #[test]
    fn leads_that_bend_spare_the_solder() {
        let mut s = chip(Alloy::TinLead);
        let bare = s.life(&TEST).unwrap();
        s.joint = Joint::Leaded {
            stiffness: 5.0,
            area: 0.4,
            height: 0.1,
        };
        let l = s.life(&TEST).unwrap();
        // 5 · 0.005² / (1.379 · 0.4 · 0.1).
        assert!((l.strain - 1.25e-4 / (LEAD_STRESS * 0.04)).abs() < 1e-12);
        assert!(l.half > 10.0 * bare.half);
        s.reach = 0.0;
        assert!(s.life(&TEST).is_err());
    }

    #[test]
    fn few_joints_fail_early() {
        assert!((until(1000.0, 0.5, 4.0) - 1000.0).abs() < 1e-9);
        // (0.01005 / 0.6931)^(1/4) = 0.347.
        assert!((until(1000.0, 0.01, 4.0) - 347.0).abs() < 1.0);
    }

    /// The example of Osterman (2018): a test from 0 to 100 °C, 24 cycles a
    /// day, for a use from 20 to 60 °C once a day: 4.77.
    #[test]
    fn a_test_stands_for_years_of_use() {
        let test = Swing {
            low: 0.0,
            high: 100.0,
            per_day: 24.0,
            dwell: 15.0,
        };
        let used = Swing {
            low: 20.0,
            high: 60.0,
            per_day: 1.0,
            dwell: 600.0,
        };
        let at = |t: Transfer| t.factor(&test, &used).unwrap();
        let fitted = at(Transfer::OstermanSac);
        assert!((fitted - 4.77).abs() < 0.01, "{fitted}");
        // By hand: 2.5^1.9 · 24^(-1/3) · e^(1414 · 3.2175e-4).
        let first = at(Transfer::TinLead);
        assert!((first - 3.116).abs() < 0.001, "{first}");
        assert!(at(Transfer::PanSac) > at(Transfer::VasudevanSac));
        assert!((Transfer::PanSac.factor(&test, &test).unwrap() - 1.0).abs() < 1e-12);
        assert!(Transfer::TinLead
            .factor(&used, &Swing { high: 0.0, ..used })
            .is_err());
    }
}
