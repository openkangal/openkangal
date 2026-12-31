// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fluid of a circuit: a gas that follows p = ρ R T, a liquid that
//! gives a little under pressure, or one that may boil.

use crate::gas::Gas;
use crate::real::Real;

/// Enthalpies are counted from here, K; heating values of fuels too.
pub(crate) const FROM: f64 = 298.15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Substance {
    Gas(Gas),
    Liquid(Liquid),
    Real(Real),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Liquid {
    /// kg/m³.
    pub density: f64,
    /// J/(kg K).
    pub cp: f64,
    pub viscosity: Thinning,
    /// Pa.
    pub bulk_modulus: f64,
    pub vapour: Vapour,
    pub air: Air,
}

/// Air that goes along with a liquid in bubbles. What dissolves in it is not
/// looked at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    /// Its part of the volume at one atmosphere, 0 to 1.
    pub share: f64,
    /// Of its pressing: 1 slowly, 1.4 quickly.
    pub exponent: f64,
}

impl Air {
    pub const NONE: Air = Air {
        share: 0.0,
        exponent: 1.2,
    };
}

/// One atmosphere, Pa.
const ATMOSPHERE: f64 = 101_325.0;

/// Viscosity of a liquid by its temperature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Thinning {
    Water,
    /// Pa s at K, falling by this part for every kelvin (exponentially).
    Falling {
        viscosity: f64,
        at: f64,
        by: f64,
    },
}

/// The pressure below which a liquid boils.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Vapour {
    /// It is not looked at.
    None,
    Water,
    /// Pa.
    At(f64),
}

impl Liquid {
    pub const WATER: Liquid = Liquid {
        density: 998.0,
        cp: 4182.0,
        viscosity: Thinning::Water,
        bulk_modulus: 2.2e9,
        vapour: Vapour::Water,
        air: Air::NONE,
    };

    /// A hydraulic oil of 46 mm²/s at 40 °C and some 6.8 at 100 °C.
    pub const HYDRAULIC_OIL: Liquid = Liquid {
        density: 870.0,
        cp: 1900.0,
        viscosity: Thinning::Falling {
            viscosity: 0.040,
            at: 313.15,
            by: 0.032,
        },
        bulk_modulus: 1.4e9,
        vapour: Vapour::None,
        air: Air::NONE,
    };

    /// Of the volume it has at one atmosphere: the bubbles and the liquid itself.
    fn volumes(&self, p: f64) -> [f64; 2] {
        // A pressure the search only passes through.
        let p = p.max(1.0);
        let Air { share, exponent } = self.air;
        let bubbles = share * (ATMOSPHERE / p).powf(1.0 / exponent);
        let liquid = (1.0 - share) * (-(p - ATMOSPHERE) / self.bulk_modulus).exp();
        [bubbles, liquid]
    }

    fn density_at(&self, p: f64) -> f64 {
        if self.air.share <= 0.0 {
            return self.density * (1.0 + (p - 1e5) / self.bulk_modulus);
        }
        // The air weighs next to nothing.
        let [bubbles, liquid] = self.volumes(p);
        self.density * (1.0 - self.air.share) / (bubbles + liquid)
    }

    /// How hard it is to press at `p`, its bubbles included, Pa.
    pub fn stiffness(&self, p: f64) -> f64 {
        let [bubbles, liquid] = self.volumes(p);
        let gives = bubbles / (self.air.exponent * p.max(1.0)) + liquid / self.bulk_modulus;
        (bubbles + liquid) / gives
    }
}

impl Substance {
    pub fn is_gas(&self) -> bool {
        matches!(self, Substance::Gas(_))
    }

    pub fn density(&self, p: f64, t: f64) -> f64 {
        match self {
            Substance::Gas(g) => p / (g.r * t),
            Substance::Liquid(l) => l.density_at(p),
            Substance::Real(r) => r.seen(p, t).density,
        }
    }

    pub fn cp(&self, t: f64) -> f64 {
        match self {
            Substance::Gas(g) => g.cp(t),
            Substance::Liquid(l) => l.cp,
            Substance::Real(r) => r.at.heat,
        }
    }

    /// J/(kg K) a stream of `t` K takes up on its way to a wall of `wall` K.
    pub(crate) fn takes(&self, t: f64, wall: f64) -> f64 {
        match self {
            Substance::Real(r) => r.takes(wall),
            _ => self.cp(t),
        }
    }

    /// The state, of a fluid that may boil.
    pub fn real(&self) -> Option<&Real> {
        match self {
            Substance::Real(r) => Some(r),
            _ => None,
        }
    }

    /// J/kg.
    pub fn enthalpy(&self, p: f64, t: f64) -> f64 {
        match self {
            Substance::Gas(g) => g.enthalpy(t),
            Substance::Liquid(l) => l.cp * (t - FROM) + p / l.density,
            Substance::Real(r) => r.seen(p, t).enthalpy,
        }
    }

    /// Internal energy, J/kg.
    pub fn energy(&self, t: f64) -> f64 {
        match self {
            Substance::Gas(g) => g.enthalpy(t) - g.r * t,
            Substance::Liquid(l) => l.cp * (t - FROM),
            Substance::Real(r) => r.at.enthalpy - r.at.pressure / r.at.density,
        }
    }

    /// Pa s.
    pub fn viscosity(&self, t: f64) -> f64 {
        match self {
            Substance::Gas(g) => g.viscosity(t),
            Substance::Real(r) => r.at.moves()[0],
            Substance::Liquid(l) => match l.viscosity {
                // Vogel's formula, 2.414e-5 · 10^(247.8 / (T - 140)).
                Thinning::Water => 2.414e-5 * 10f64.powf(247.8 / (t.max(250.0) - 140.0)),
                Thinning::Falling { viscosity, at, by } => {
                    viscosity * (-by * (t - at)).clamp(-20.0, 20.0).exp()
                }
            },
        }
    }

    /// W/(m K).
    pub fn conductivity(&self, t: f64) -> f64 {
        match self {
            Substance::Gas(g) => g.conductivity(t),
            Substance::Real(r) => r.at.moves()[1],
            Substance::Liquid(l) => match l.viscosity {
                // A parabola through the table of water between 0 and 100 °C
                // (F. P. Incropera, D. P. DeWitt, table A.6).
                Thinning::Water => {
                    let t = t.clamp(273.15, 400.0);
                    -0.5752 + 6.397e-3 * t - 8.151e-6 * t * t
                }
                // Mineral oils lie between 0.12 and 0.15.
                Thinning::Falling { .. } => 0.13,
            },
        }
    }

    /// Viscosity times heat capacity over conductivity.
    pub fn prandtl(&self, t: f64) -> f64 {
        self.viscosity(t) * self.cp(t) / self.conductivity(t)
    }

    /// Ratio of the heat capacities of a gas; 1 for a liquid.
    pub fn gamma(&self, t: f64) -> f64 {
        match self {
            Substance::Gas(g) => g.gamma(t),
            Substance::Liquid(_) | Substance::Real(_) => 1.0,
        }
    }

    /// The pressure it boils below at `t`, when that is looked at.
    pub fn boils_below(&self, t: f64) -> Option<f64> {
        let Substance::Liquid(l) = self else {
            return None;
        };
        match l.vapour {
            Vapour::None => None,
            Vapour::At(p) => Some(p),
            Vapour::Water => Some(boiling_pressure(t)),
        }
    }
}

/// The pressure water boils below at `t`, Pa: Magnus' formula.
pub(crate) fn boiling_pressure(t: f64) -> f64 {
    let c = t - 273.15;
    610.94 * (17.625 * c / (c + 243.04)).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, part: f64) {
        assert!((a - b).abs() <= part * b.abs(), "{a} {b}");
    }

    /// Against the usual tables of air and water.
    #[test]
    fn known_values() {
        let air = Substance::Gas(Gas::AIR);
        near(air.cp(300.0), 1005.0, 0.003);
        near(air.cp(1000.0), 1141.0, 0.003);
        // h(1000 K) - h(300 K) = 1046.04 - 300.19 kJ/kg.
        let gained = air.enthalpy(1e5, 1000.0) - air.enthalpy(1e5, 300.0);
        near(gained, 745_850.0, 0.002);
        near(air.viscosity(300.0), 1.846e-5, 0.01);
        near(air.density(101_325.0, 288.15), 1.225, 0.001);
        let water = Substance::Liquid(Liquid::WATER);
        near(water.viscosity(293.15), 1.002e-3, 0.01);
        near(water.viscosity(353.15), 3.54e-4, 0.02);
        near(water.conductivity(293.15), 0.600, 0.01);
        near(water.prandtl(353.15), 2.2, 0.03);
        near(water.boils_below(293.15).unwrap(), 2339.0, 0.01);
        near(water.boils_below(353.15).unwrap(), 47_400.0, 0.02);
    }

    /// Oil with a hundredth of air: 208.4, 575.8, 1324.1 and 1395.0 MPa at 5, 10, 50 and
    /// 200 bar; the density changes with it.
    #[test]
    fn air_makes_oil_soft() {
        let oil = Liquid {
            air: Air {
                share: 0.01,
                exponent: 1.0,
            },
            ..Liquid::HYDRAULIC_OIL
        };
        for (bar, known) in [(5.0, 208.4), (10.0, 575.8), (50.0, 1324.1), (200.0, 1395.0)] {
            let p = 1e5 * bar;
            near(oil.stiffness(p), 1e6 * known, 5e-4);
            let of = Substance::Liquid(oil);
            let [a, b] = [p - 100.0, p + 100.0].map(|p| of.density(p, 300.0));
            near(
                of.density(p, 300.0) * 200.0 / (b - a),
                oil.stiffness(p),
                1e-5,
            );
        }
    }

    /// The enthalpy goes on straight where the heat capacity is held.
    #[test]
    fn the_enthalpy_has_no_steps() {
        let air = Substance::Gas(Gas::AIR);
        for t in [200.0, 1000.0, 6000.0] {
            let [a, b] = [t - 0.01, t + 0.01].map(|t| air.enthalpy(1e5, t));
            near((b - a) / 0.02, air.cp(t), 1e-3);
        }
    }
}
