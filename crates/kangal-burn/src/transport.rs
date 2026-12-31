// SPDX-License-Identifier: AGPL-3.0-or-later
//! How heat and gases spread in a mixture, from two numbers for each gas: the size of
//! its molecules and how strongly they draw each other. R. A. Svehla, "Estimated
//! Viscosities and Thermal Conductivities of Gases at High Temperatures", NASA TR
//! R-132, 1962, table I; collision integrals after P. D. Neufeld, A. R. Janzen and
//! R. A. Aziz, Journal of Chemical Physics 57, 1972.

use crate::gas::{Gas, R};
use crate::Mixture;

const ATM: f64 = 101_325.0;

/// Size, 10⁻¹⁰ m, and draw over Boltzmann's constant, K.
fn molecule(g: Gas) -> Option<[f64; 2]> {
    Some(match g {
        Gas::Hydrogen => [2.827, 59.7],
        Gas::Oxygen => [3.467, 106.7],
        Gas::Nitrogen => [3.798, 71.4],
        Gas::Argon => [3.542, 93.3],
        Gas::Steam => [2.641, 809.1],
        Gas::CarbonMonoxide => [3.690, 91.7],
        Gas::CarbonDioxide => [3.941, 195.2],
        Gas::Methane => [3.758, 148.6],
        Gas::Propane => [5.118, 237.1],
        // As dodecane, from its critical point, 658 K and 754 cm³/mol: 0.841 V^(1/3) and
        // 0.77 T (R. B. Bird, W. E. Stewart and E. N. Lightfoot, Transport Phenomena,
        // 1960, equations 1.4-11 and 1.4-12).
        Gas::Kerosene => [7.655, 506.7],
        _ => return None,
    })
}

/// For viscosity, at `t` over the draw.
fn hinders_shear(t: f64) -> f64 {
    1.16145 * t.powf(-0.14874) + 0.52487 * (-0.77320 * t).exp() + 2.16178 * (-2.43787 * t).exp()
}

/// For one gas among another.
fn hinders_spread(t: f64) -> f64 {
    1.06036 * t.powf(-0.15610)
        + 0.19300 * (-0.47635 * t).exp()
        + 1.03587 * (-1.52996 * t).exp()
        + 1.76474 * (-3.89411 * t).exp()
}

/// Pa s
fn viscosity(g: Gas, [size, draw]: [f64; 2], t: f64) -> f64 {
    2.6693e-6 * (g.mass() * 1e3 * t).sqrt() / (size * size * hinders_shear(t / draw))
}

/// W/(m K), with the heat the molecules carry inside.
fn conductivity(g: Gas, molecule: [f64; 2], t: f64) -> f64 {
    let inside = 1.32 * (g.heat_capacity(t) - R) + 1.77 * R;
    viscosity(g, molecule, t) / g.mass() * inside
}

/// m²/s of two gases into each other.
fn spreads(a: (Gas, [f64; 2]), b: (Gas, [f64; 2]), t: f64, pressure: f64) -> f64 {
    let size = 0.5 * (a.1[0] + b.1[0]);
    let draw = (a.1[1] * b.1[1]).sqrt();
    let light = 1e-3 / a.0.mass() + 1e-3 / b.0.mass();
    1.8583e-7 * (t * t * t * light).sqrt()
        / (pressure / ATM * size * size * hinders_spread(t / draw))
}

/// What spreads in a mixture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spreading {
    /// Of heat, W/(m K).
    pub heat: f64,
    /// Of each gas into the rest, m²/s; zero for a gas whose molecules are not known.
    pub gases: [f64; Gas::COUNT],
}

/// Gases without known molecules count as nitrogen for the heat.
pub fn spreading(mixture: &Mixture, t: f64, pressure: f64) -> Spreading {
    let usual = [3.798, 71.4];
    let all = mixture.amount();
    let parts: Vec<(Gas, f64, [f64; 2])> = (mixture.parts())
        .map(|(g, n)| (g, n / all, molecule(g).unwrap_or(usual)))
        .collect();
    let (mut along, mut across) = (0.0, 0.0);
    for (g, x, m) in &parts {
        let own = conductivity(*g, *m, t);
        along += x * own;
        across += x / own;
    }
    let mass = mixture.mass() / all;
    let mut gases = [0.0; Gas::COUNT];
    for g in Gas::ALL {
        let Some(own) = molecule(g) else { continue };
        let (mut others, mut hinder) = (0.0, 0.0);
        for (other, x, m) in parts.iter().filter(|p| p.0 != g) {
            others += x * other.mass();
            hinder += x / spreads((g, own), (*other, *m), t, pressure);
        }
        // A gas by itself spreads in itself.
        gases[g as usize] = match hinder > 0.0 {
            true => others / mass / hinder,
            false => spreads((g, own), (g, own), t, pressure),
        };
    }
    Spreading {
        heat: 0.5 * (along + 1.0 / across),
        gases,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Air at 300 K: 0.0263 W/(m K), at 1000 K 0.0667 (F. P. Incropera and D. P. DeWitt,
    /// Fundamentals of Heat and Mass Transfer, table A.4).
    #[test]
    fn air_leads_heat_as_measured() {
        let at = |t| spreading(&Mixture::air(), t, ATM).heat;
        assert!((at(300.0) / 0.0263 - 1.0).abs() < 0.04, "{}", at(300.0));
        assert!((at(1000.0) / 0.0667 - 1.0).abs() < 0.06, "{}", at(1000.0));
    }

    /// Oxygen in nitrogen at 0 °C and 1 atm: 0.181 cm²/s (the same tables of heat and
    /// mass transfer give 0.18).
    #[test]
    fn gases_spread_as_measured() {
        let trace = Mixture::of(&[(Gas::Nitrogen, 1.0), (Gas::Oxygen, 1e-6)]);
        let found = spreading(&trace, 273.15, ATM);
        let oxygen = found.gases[Gas::Oxygen as usize];
        assert!((oxygen / 0.181e-4 - 1.0).abs() < 0.05, "{oxygen}");
        let pressed = spreading(&trace, 273.15, 2.0 * ATM);
        assert!((pressed.gases[Gas::Oxygen as usize] / oxygen - 0.5).abs() < 1e-9);
        assert!(found.gases[Gas::Hydrogen as usize] > 3.0 * oxygen);
    }
}
