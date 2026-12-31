// SPDX-License-Identifier: AGPL-3.0-or-later
//! A gas that follows p = ρ R T, one alone or several mixed. The heat it
//! holds comes from `kangal-burn`, which has it for every gas of a flame.

use crate::substance::FROM;
use kangal_burn::{flame_complete, BurnError, Feed, Fuel, Mixture, HOTTEST, MEET, R};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gas {
    /// Gas constant, J/(kg K).
    pub r: f64,
    pub heat: Heat,
    /// Viscosity after Sutherland: Pa s at K, and his constant, K.
    pub viscosity: [f64; 3],
    /// The share of dry air in it, by mass: how air leads heat was measured.
    pub air: f64,
}

/// Heat capacity at constant pressure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Heat {
    /// J/(kg K).
    Constant(f64),
    /// Of dry air by its temperature.
    Air,
    /// Of any mixture: see [`Gas::of`].
    By(Numbers),
}

/// Below and above [`MEET`]: a₀ + a₁T + … + a₄T⁴ is the heat capacity,
/// J/(kg K); its integral and a₅ are the enthalpy, J/kg, none at 25 °C.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numbers([[f64; 6]; 2]);

/// The data of the gases begin here, K; the heat capacity stays as it is
/// there below.
const COLDEST: f64 = 200.0;

/// How dry air leads heat, W/(m K) at K, and the constant for its growth
/// after Sutherland, K; within 2 % from 160 to 2000 K (F. M. White, *Viscous
/// Fluid Flow*, table 1-3).
const AIR_LEADS: [f64; 3] = [0.0241, 273.0, 194.0];

impl Numbers {
    fn of(mixture: &Mixture) -> Numbers {
        let mut own = Numbers(mixture.heat_numbers());
        let formed = own.enthalpy(FROM);
        own.0.iter_mut().for_each(|a| a[5] -= formed);
        // The two ranges miss each other by a hair; a search wants no step.
        let [below, above] = own.0.map(|a| Numbers([a; 2]).enthalpy(MEET));
        own.0[1][5] += below - above;
        own
    }

    fn even(cp: f64) -> Numbers {
        Numbers([[cp, 0.0, 0.0, 0.0, 0.0, -cp * FROM]; 2])
    }

    fn at(&self, t: f64) -> &[f64; 6] {
        &self.0[usize::from(t >= MEET)]
    }

    fn cp(&self, t: f64) -> f64 {
        let t = t.clamp(COLDEST, HOTTEST);
        let a = self.at(t);
        a[0] + t * (a[1] + t * (a[2] + t * (a[3] + t * a[4])))
    }

    fn enthalpy(&self, t: f64) -> f64 {
        let within = t.clamp(COLDEST, HOTTEST);
        let a = self.at(within);
        let w = within;
        let sum =
            w * (a[0] + w * (a[1] / 2.0 + w * (a[2] / 3.0 + w * (a[3] / 4.0 + w * a[4] / 5.0))));
        a[5] + sum + self.cp(w) * (t - w)
    }
}

/// Asked for at every step of a search, so worked out once.
fn air() -> &'static Numbers {
    static AIR: OnceLock<Numbers> = OnceLock::new();
    AIR.get_or_init(|| Numbers::of(&Mixture::air()))
}

impl Gas {
    pub const AIR: Gas = Gas {
        r: 287.05,
        heat: Heat::Air,
        viscosity: [1.716e-5, 273.15, 110.4],
        air: 1.0,
    };

    /// A mixture that stays as it is. It is as thick as air, which holds
    /// within some 5 % for what a lean flame leaves.
    pub fn of(mixture: &Mixture) -> Gas {
        Gas {
            r: R * mixture.amount() / mixture.mass(),
            heat: Heat::By(Numbers::of(mixture)),
            viscosity: Gas::AIR.viscosity,
            air: 0.0,
        }
    }

    /// The vapour of water. Its viscosity: F. M. White, *Viscous Fluid
    /// Flow*, table 1-2.
    pub fn steam() -> Gas {
        Gas {
            viscosity: [1.12e-5, 350.0, 1064.0],
            ..Gas::of(&Mixture::of(&[(kangal_burn::Gas::Steam, 1.0)]))
        }
    }

    /// What is left when `fuel` has burnt with just the air it needs. A lean
    /// flame leaves this and the air it did not need. Nothing falls apart,
    /// so that above some 1900 K the gas comes out a little too hot.
    pub fn burnt(fuel: Fuel) -> Result<Gas, BurnError> {
        let settled = flame_complete(&Feed::new(fuel, 1.0), 101_325.0)?;
        Ok(Gas::of(&settled.mixture))
    }

    fn numbers(&self) -> Numbers {
        match self.heat {
            Heat::Constant(cp) => Numbers::even(cp),
            Heat::Air => *air(),
            Heat::By(n) => n,
        }
    }

    /// This gas with `others`, each with its share of the whole mass.
    pub(crate) fn with(&self, others: impl Iterator<Item = (Gas, f64)>) -> Gas {
        let own = self.numbers();
        let mut out = Gas {
            heat: Heat::By(own),
            ..*self
        };
        let mut heat = own.0;
        for (gas, share) in others {
            let part = share.clamp(0.0, 1.0);
            out.r += part * (gas.r - self.r);
            out.air += part * (gas.air - self.air);
            let of = gas.numbers().0;
            for (sum, (a, b)) in heat.iter_mut().zip(of.iter().zip(&own.0)) {
                for (s, (a, b)) in sum.iter_mut().zip(a.iter().zip(b)) {
                    *s += part * (a - b);
                }
            }
            // By the viscosity at the temperature this gas is told at.
            let at = self.viscosity[1];
            out.viscosity[0] += part * (sutherland(&gas.viscosity, at) - self.viscosity[0]);
            out.viscosity[2] += part * (gas.viscosity[2] - self.viscosity[2]);
        }
        out.heat = Heat::By(Numbers(heat));
        out
    }

    pub fn cp(&self, t: f64) -> f64 {
        match &self.heat {
            Heat::Constant(cp) => *cp,
            Heat::Air => air().cp(t),
            Heat::By(n) => n.cp(t),
        }
    }

    /// J/kg from 25 °C on.
    pub fn enthalpy(&self, t: f64) -> f64 {
        match &self.heat {
            Heat::Constant(cp) => cp * (t - FROM),
            Heat::Air => air().enthalpy(t),
            Heat::By(n) => n.enthalpy(t),
        }
    }

    /// Ratio of the heat capacities.
    pub fn gamma(&self, t: f64) -> f64 {
        let cp = self.cp(t);
        cp / (cp - self.r)
    }

    /// Pa s.
    pub fn viscosity(&self, t: f64) -> f64 {
        sutherland(&self.viscosity, t)
    }

    /// W/(m K). Of air as measured, of other gases after A. Eucken, *Physikalische Zeitschrift* 14 (1913), with
    /// the later number 5/4 for the motion inside the molecules (R. B. Bird,
    /// W. E. Stewart, E. N. Lightfoot, *Transport Phenomena*, chapter 9);
    /// of a mixture by the shares of both.
    pub fn conductivity(&self, t: f64) -> f64 {
        let found = self.viscosity(t) * (self.cp(t) + 1.25 * self.r);
        self.air * sutherland(&AIR_LEADS, t) + (1.0 - self.air) * found
    }
}

fn sutherland([mu, at, s]: &[f64; 3], t: f64) -> f64 {
    mu * (t / at).powf(1.5) * (at + s) / (t + s)
}

/// The part of the mass of humid air that is water vapour, by its relative
/// humidity (0 to 1), pressure, Pa, and temperature, K; at most as much as
/// saturated air holds.
pub fn vapour_in_air(humidity: f64, p: f64, t: f64) -> f64 {
    let pressed = humidity.clamp(0.0, 1.0) * crate::substance::boiling_pressure(t);
    let part = (pressed / p).min(1.0);
    let light = kangal_burn::Gas::Steam.mass() / Mixture::air().mass();
    light * part / (1.0 - (1.0 - light) * part)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, part: f64) {
        assert!((a - b).abs() <= part * b.abs(), "{a} {b}");
    }

    #[test]
    fn a_mixture_lies_between_its_parts() {
        let steam = Gas::steam();
        near(steam.r, 461.5, 1e-3);
        // Steam tables at low pressure: 1.88 kJ/(kg K) at 100 °C.
        near(steam.cp(373.15), 1890.0, 0.01);
        near(steam.viscosity(373.15), 1.2e-5, 0.02);
        let half = Gas::AIR.with([(steam, 0.5)].into_iter());
        for t in [250.0, 700.0, 1500.0] {
            near(half.cp(t), 0.5 * (steam.cp(t) + Gas::AIR.cp(t)), 1e-9);
            let h = 0.5 * (steam.enthalpy(t) + Gas::AIR.enthalpy(t));
            near(half.enthalpy(t), h, 1e-9);
        }
        near(half.r, 0.5 * (steam.r + Gas::AIR.r), 1e-12);
        let dry = Gas::AIR.with([(steam, 0.0)].into_iter());
        near(
            dry.conductivity(373.15),
            Gas::AIR.conductivity(373.15),
            1e-12,
        );
        let constant = Gas {
            heat: Heat::Constant(1000.0),
            ..Gas::AIR
        };
        let same = constant.with([(steam, 0.0)].into_iter());
        near(same.enthalpy(500.0), constant.enthalpy(500.0), 1e-9);
    }

    /// Air at 300 K: 0.0263 W/(m K), at 1000 K 0.0667 (F. P. Incropera, D.
    /// P. DeWitt, *Fundamentals of Heat and Mass Transfer*, table A.4).
    #[test]
    fn air_leads_heat() {
        near(Gas::AIR.conductivity(300.0), 0.0263, 0.01);
        near(Gas::AIR.conductivity(1000.0), 0.0667, 0.02);
    }

    /// Saturated air of 20 °C and one atmosphere holds 14.7 g of water for a
    /// kilogram of dry air.
    #[test]
    fn humid_air() {
        let y = vapour_in_air(1.0, 101_325.0, 293.15);
        near(y / (1.0 - y), 0.0147, 0.01);
        assert_eq!(vapour_in_air(0.0, 101_325.0, 293.15), 0.0);
    }
}
