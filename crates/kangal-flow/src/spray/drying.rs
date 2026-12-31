// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a drop dries, boils and takes heat: B. Abramzon, W. A. Sirignano, Droplet vaporization
//! model for spray combustion calculations, International Journal of Heat and Mass Transfer 32
//! (1989), as arXiv 2201.02818 gives it, with the heat and mass of a ball in a stream after
//! W. E. Ranz, W. R. Marshall (1952).

/// Pa.
const ATMOSPHERE: f64 = 101_325.0;
/// J/(mol K).
const GAS_CONSTANT: f64 = 8.314_462_618;
/// The fitted correction holds for transfer numbers up to this.
const MOST: f64 = 20.0;
/// Below this the correction is nothing.
const SLIGHT: f64 = 0.01;

/// The liquid of a drop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Liquid {
    /// Pa s, N/m, J/(kg K).
    pub viscosity: f64,
    pub tension: f64,
    pub heat_capacity: f64,
    /// Heat of evaporation, J/kg.
    pub latent: f64,
    /// Of its vapour: kg/mol, J/(kg K), and how fast it spreads in the gas, m²/s.
    pub molar_mass: f64,
    pub vapour_capacity: f64,
    pub spreads: f64,
    pub vapour: Vapour,
}

/// The pressure of its vapour over the temperature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Vapour {
    /// Of water between about 0 and 100 °C.
    Water,
    /// By Clausius and Clapeyron from where it boils at one atmosphere, K.
    Boils(f64),
}

/// The gas a drop flies in, even all over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gaseous {
    pub density: f64,
    pub viscosity: f64,
    pub conductivity: f64,
    pub heat_capacity: f64,
    /// kg/mol.
    pub molar_mass: f64,
    /// Pa, absolute.
    pub pressure: f64,
}

/// What passes the skin of a drop.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dries {
    /// kg/s that leave it.
    pub loses: f64,
    /// W that enter it from the gas; the evaporation takes its heat from them.
    pub enters: f64,
    /// Numbers of Sherwood and Nusselt, and the two transfer numbers.
    pub sherwood: f64,
    pub nusselt: f64,
    pub by_mass: f64,
    pub by_heat: f64,
}

impl Liquid {
    /// Near 25 °C.
    pub const WATER: Liquid = Liquid {
        viscosity: 8.9e-4,
        tension: 0.0728,
        heat_capacity: 4180.0,
        latent: 2.45e6,
        molar_mass: 18.015e-3,
        vapour_capacity: 1900.0,
        spreads: 2.6e-5,
        vapour: Vapour::Water,
    };

    /// Pa at `t` K.
    pub fn vapour_pressure(&self, t: f64) -> f64 {
        match self.vapour {
            Vapour::Water => 1000.0 * (16.6536 - 4030.183 / (t - 38.15).max(1.0)).exp(),
            Vapour::Boils(at) => {
                let steep = self.latent * self.molar_mass / GAS_CONSTANT;
                ATMOSPHERE * (steep * (1.0 / at - 1.0 / t)).exp()
            }
        }
    }

    /// K, where its vapour has this pressure.
    pub fn boils_at(&self, pressure: f64) -> f64 {
        let (mut low, mut high) = (100.0, 1500.0);
        for _ in 0..80 {
            let middle = 0.5 * (low + high);
            match self.vapour_pressure(middle) < pressure {
                true => low = middle,
                false => high = middle,
            }
        }
        0.5 * (low + high)
    }

    /// The part of the gas by mass that is its vapour, right at a surface of `t` K.
    pub fn at_surface(&self, gas: &Gaseous, t: f64) -> f64 {
        let moles = (self.vapour_pressure(t) / gas.pressure).min(1.0);
        let own = moles * self.molar_mass;
        own / (own + (1.0 - moles) * gas.molar_mass)
    }

    /// A drop of `diameter` m and `t` K in gas of `around` K of which the part `share` is its
    /// vapour already; `reynolds`: of its motion through the gas.
    pub fn dries(
        &self,
        gas: &Gaseous,
        (diameter, t): (f64, f64),
        (around, share): (f64, f64),
        reynolds: f64,
    ) -> Dries {
        let prandtl = gas.heat_capacity * gas.viscosity / gas.conductivity;
        let schmidt = gas.viscosity / (gas.density * self.spreads);
        let moved = |by: f64| 2.0 + 0.6 * reynolds.max(0.0).sqrt() * by.cbrt();
        let (still_n, still_s) = (moved(prandtl), moved(schmidt));
        let ball = std::f64::consts::PI * diameter;
        let surface = self.at_surface(gas, t);
        let boiling = self.vapour_pressure(t) >= 0.99 * gas.pressure;
        if boiling && around > t {
            // As fast as the heat comes in.
            let by_heat = (self.vapour_capacity * (around - t) / self.latent).min(MOST);
            let nusselt = 2.0 + (still_n - 2.0) / thickens(by_heat);
            let loses = ball * gas.conductivity / self.vapour_capacity * nusselt * by_heat.ln_1p();
            return Dries {
                loses,
                enters: loses * self.latent,
                sherwood: still_s,
                nusselt,
                by_mass: MOST,
                by_heat,
            };
        }
        let by_mass = ((surface - share) / (1.0 - surface).max(1e-9)).min(MOST);
        if by_mass <= 0.0 {
            // Vapour that settles on a drop is not followed.
            return Dries {
                loses: 0.0,
                enters: ball * gas.conductivity * still_n * (around - t),
                sherwood: still_s,
                nusselt: still_n,
                by_mass: 0.0,
                by_heat: 0.0,
            };
        }
        let lewis = schmidt / prandtl;
        let sherwood = 2.0 + (still_s - 2.0) / thickens(by_mass);
        let mut nusselt = still_n;
        let heat_by = |nusselt: f64| {
            let power = self.vapour_capacity / gas.heat_capacity * sherwood / nusselt / lewis;
            ((power * by_mass.ln_1p()).exp_m1()).min(MOST)
        };
        let mut by_heat = heat_by(nusselt);
        if by_mass > SLIGHT {
            for _ in 0..60 {
                nusselt = 2.0 + (still_n - 2.0) / thickens(by_heat);
                let next = 0.5 * (by_heat + heat_by(nusselt));
                let still = (next - by_heat).abs() < 1e-6;
                by_heat = next;
                if still {
                    break;
                }
            }
        }
        Dries {
            loses: ball * gas.density * self.spreads * sherwood * by_mass.ln_1p(),
            enters: ball * gas.conductivity * nusselt * (around - t) * by_heat.ln_1p() / by_heat,
            sherwood,
            nusselt,
            by_mass,
            by_heat,
        }
    }

    /// K, that a drop comes to rest at in gas of `around` K.
    pub fn wet_bulb(&self, gas: &Gaseous, around: f64, share: f64) -> f64 {
        let (mut low, mut high) = (0.5 * around, around.min(self.boils_at(gas.pressure)));
        for _ in 0..80 {
            let t = 0.5 * (low + high);
            let d = self.dries(gas, (1e-4, t), (around, share), 0.0);
            match d.enters > d.loses * self.latent {
                true => low = t,
                false => high = t,
            }
        }
        0.5 * (low + high)
    }
}

/// The film of a drop grows thicker by what streams off it.
fn thickens(by: f64) -> f64 {
    if by < 1e-9 {
        return 1.0;
    }
    (1.0 + by).powf(0.7) * by.ln_1p() / by
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The film values held fixed, so that the algebra alone is asked.
    const AIR: Gaseous = Gaseous {
        density: 1.10,
        viscosity: 1.9e-5,
        conductivity: 0.0271,
        heat_capacity: 1010.0,
        molar_mass: 28.96e-3,
        pressure: 101_325.0,
    };

    /// The square of the diameter falls evenly: 100 µm of water at 300 K last 1.96 s.
    #[test]
    fn a_drop_that_dries() {
        let d = 1e-4;
        let still = Liquid::WATER.dries(&AIR, (d, 300.0), (340.0, 0.0), 0.0);
        assert!((still.by_mass / 0.02248 - 1.0).abs() < 1e-3, "{still:?}");
        let slope = 4.0 * still.loses / (std::f64::consts::PI * d * 997.0);
        assert!((slope / 5.101747e-9 - 1.0).abs() < 1e-4, "{slope}");
        assert!((d * d / slope - 1.9601).abs() < 1e-3);
        let moves = Liquid::WATER.dries(&AIR, (d, 300.0), (340.0, 0.0), 100.0);
        assert!((moves.sherwood - 7.2122).abs() < 1e-3, "{moves:?}");
        assert!((moves.nusselt - 7.3015).abs() < 1e-3, "{moves:?}");
        assert!((moves.by_heat - 0.04502).abs() < 1e-4, "{moves:?}");
    }

    /// Air of 40 °C, dry and with 30 and 60 % of the vapour it can hold; tables of moist air
    /// say 13.9, 24.6 and 32.3 °C.
    #[test]
    fn a_wet_bulb() {
        let around = 313.15;
        let water = Liquid::WATER;
        for (part, wanted) in [(0.0, 14.042), (0.3, 24.804), (0.6, 32.430)] {
            let moles = part * water.vapour_pressure(around) / AIR.pressure;
            let own = moles * water.molar_mass;
            let share = own / (own + (1.0 - moles) * AIR.molar_mass);
            let t = water.wet_bulb(&AIR, around, share) - 273.15;
            assert!((t - wanted).abs() < 0.02, "{part}: {t}");
        }
    }

    #[test]
    fn a_liquid_told_by_where_it_boils() {
        let own = Liquid {
            vapour: Vapour::Boils(351.4),
            ..Liquid::WATER
        };
        assert!((own.boils_at(101_325.0) - 351.4).abs() < 1e-6);
        assert!((Liquid::WATER.boils_at(101_325.0) - 373.15).abs() < 1.0);
        // It boils: all that comes in goes into the vapour, and none warms it.
        let hot = own.dries(&AIR, (1e-4, 351.4), (600.0, 0.0), 10.0);
        assert!(hot.loses > 0.0 && (hot.enters / hot.loses / own.latent - 1.0).abs() < 1e-12);
    }
}
