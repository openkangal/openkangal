// SPDX-License-Identifier: AGPL-3.0-or-later
//! How fast fuels burn, told by one or two steps for the hundreds that take place.
//! Here for gas that ignites by itself and for flames that go out: they show the way
//! things go and no more. A flame that travels has rates of its own, set to measured
//! speeds: [`crate::travelling`].
//!
//! Methane, and carbon monoxide: C. K. Westbrook and F. L. Dryer, "Simplified Reaction
//! Mechanisms for the Oxidation of Hydrocarbon Fuels in Flames", Combustion Science
//! and Technology 27, 1981, as given in Z. Wei and others, ACS Omega 6, 2021, equations
//! 1 to 7. Propane: the same authors in Progress in Energy and Combustion Science 10,
//! 1984, as given in W. A. Sirignano, arXiv 2005.13678, equation 32.

use crate::gas::{Gas, R};
use crate::{Fuel, Mixture};

/// J/mol in a kcal/mol.
const KCAL: f64 = 4184.0;
/// Below this share of all gas, orders below one are led to zero: a gas that is not
/// there does not burn.
const NEARLY_NONE: f64 = 1e-5;

/// One reaction, and its way back where there is one.
#[derive(Clone, Debug, PartialEq)]
pub struct Reaction {
    /// mol made by one mol of it; negative: taken.
    pub makes: Vec<(Gas, f64)>,
    pub speed: Speed,
    pub back: Option<Speed>,
}

/// `factor` exp(-`energy` / (R T)) times the amounts in a volume, each to its order.
#[derive(Clone, Debug, PartialEq)]
pub struct Speed {
    /// With amounts in mol/m³ it gives mol/(m³ s).
    pub factor: f64,
    /// J/mol
    pub energy: f64,
    pub orders: Vec<(Gas, f64)>,
}

/// Into how many steps burning is parted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Steps {
    /// To carbon dioxide and water at once: too hot where the flame is hot.
    One,
    /// To carbon monoxide first, which burns more slowly and is made again in the heat.
    Two,
}

impl Speed {
    /// `factor` and `energy` in cm, s, mol and kcal, as the sources give them.
    pub(crate) fn printed(factor: f64, energy: f64, orders: &[(Gas, f64)]) -> Speed {
        let order: f64 = orders.iter().map(|o| o.1).sum();
        Speed {
            // mol/cm³ is 10⁶ mol/m³.
            factor: factor * 1e6f64.powf(1.0 - order),
            energy: energy * KCAL,
            orders: orders.to_vec(),
        }
    }

    /// mol/(m³ s). `held`: mol/m³ of each gas; `all`: of all together.
    pub fn at(&self, held: &[f64; Gas::COUNT], all: f64, t: f64) -> f64 {
        self.fading(held, NEARLY_NONE * all, t)
    }

    /// The same, with orders below one led to zero below `few` mol/m³.
    pub(crate) fn fading(&self, held: &[f64; Gas::COUNT], few: f64, t: f64) -> f64 {
        let amounts: f64 = (self.orders.iter())
            .map(|(g, order)| {
                let c = held[*g as usize].max(0.0);
                if *order < 1.0 {
                    // Smooth, so that steps can settle there.
                    c * (c * c + few * few).powf(0.5 * (order - 1.0))
                } else {
                    c.powf(*order)
                }
            })
            .product();
        self.factor * (-self.energy / (R * t)).exp() * amounts
    }
}

impl Reaction {
    /// mol/(m³ s), less what goes back.
    pub fn rate(&self, held: &[f64; Gas::COUNT], all: f64, t: f64) -> f64 {
        let back = self.back.as_ref().map_or(0.0, |s| s.at(held, all, t));
        self.speed.at(held, all, t) - back
    }
}

/// What the burning of `g`, with `c` atoms of carbon and `h` of hydrogen, makes.
pub(crate) fn whole(g: Gas, c: f64, h: f64) -> Vec<(Gas, f64)> {
    vec![
        (g, -1.0),
        (Gas::Oxygen, -(c + 0.25 * h)),
        (Gas::CarbonDioxide, c),
        (Gas::Steam, 0.5 * h),
    ]
}

/// The steps by which `fuel` burns; `None` where no source gives them.
pub fn reactions(fuel: Fuel, steps: Steps) -> Option<Vec<Reaction>> {
    use Gas::{CarbonDioxide, CarbonMonoxide, Methane, Oxygen, Propane, Steam};
    let one = |makes, speed| Reaction {
        makes,
        speed,
        back: None,
    };
    match (fuel, steps) {
        (Fuel::Methane, Steps::One) => Some(vec![one(
            whole(Methane, 1.0, 4.0),
            Speed::printed(1.3e8, 48.4, &[(Methane, -0.3), (Oxygen, 1.3)]),
        )]),
        (Fuel::Methane, Steps::Two) => Some(vec![
            one(
                vec![
                    (Methane, -1.0),
                    (Oxygen, -1.5),
                    (CarbonMonoxide, 1.0),
                    (Steam, 2.0),
                ],
                Speed::printed(2.8e9, 48.4, &[(Methane, -0.3), (Oxygen, 1.3)]),
            ),
            Reaction {
                makes: vec![(CarbonMonoxide, -1.0), (Oxygen, -0.5), (CarbonDioxide, 1.0)],
                speed: Speed::printed(
                    10f64.powf(14.6),
                    40.0,
                    &[(CarbonMonoxide, 1.0), (Steam, 0.5), (Oxygen, 0.25)],
                ),
                back: Some(Speed::printed(5e8, 40.0, &[(CarbonDioxide, 1.0)])),
            },
        ]),
        (Fuel::Propane, Steps::One) => Some(vec![one(
            whole(Propane, 3.0, 8.0),
            Speed::printed(8.6e11, 30.0, &[(Propane, 0.1), (Oxygen, 1.65)]),
        )]),
        _ => None,
    }
}

/// Of one m³ at `t` and `pressure`: mol of each gas, and of all.
pub(crate) fn held(mixture: &Mixture, t: f64, pressure: f64) -> ([f64; Gas::COUNT], f64) {
    let all = pressure / (R * t);
    let part = all / mixture.amount();
    (mixture.mol.map(|n| n * part), all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gas::Element;

    fn all() -> Vec<Reaction> {
        [
            (Fuel::Methane, Steps::One),
            (Fuel::Methane, Steps::Two),
            (Fuel::Propane, Steps::One),
        ]
        .into_iter()
        .flat_map(|(f, s)| reactions(f, s).unwrap())
        .collect()
    }

    #[test]
    fn reactions_keep_the_atoms() {
        for r in all() {
            for e in Element::ALL {
                let left: f64 = r.makes.iter().map(|(g, n)| n * g.atoms(e)).sum();
                assert!(left.abs() < 1e-12, "{r:?}");
            }
        }
    }

    /// Sirignano writes the rate of propane with shares of the mass, kg and m³: the
    /// share of propane falls by 4.788e8 (kg/m³)^0.75 times the shares to 0.1 and 1.65
    /// times exp(-50.237 300 K / T) a second.
    #[test]
    fn propane_burns_as_in_the_source() {
        let r = &reactions(Fuel::Propane, Steps::One).unwrap()[0];
        let (t, density) = (1500.0, 0.25);
        let (fuel, oxygen) = (0.03, 0.2);
        let mut c = [0.0; Gas::COUNT];
        c[Gas::Propane as usize] = fuel * density / Gas::Propane.mass();
        c[Gas::Oxygen as usize] = oxygen * density / Gas::Oxygen.mass();
        let falls = r.rate(&c, 10.0, t) * Gas::Propane.mass() / density;
        let source = 4.788e8
            * density.powf(0.75)
            * fuel.powf(0.1)
            * oxygen.powf(1.65)
            * (-50.237 * 300.0 / t).exp();
        assert!((falls / source - 1.0).abs() < 0.03, "{falls} {source}");
    }

    #[test]
    fn nothing_burns_without_fuel_or_oxygen() {
        for r in all() {
            assert_eq!(r.speed.at(&[0.0; Gas::COUNT], 10.0, 1800.0), 0.0);
        }
    }
}
