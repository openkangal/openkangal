// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fuels, the air they need, and what goes into a flame.

use crate::gas::{Element, Gas};
use crate::{BurnError, Mixture};

/// The reference temperature of heats of formation, K.
const USUAL: f64 = 298.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fuel {
    Hydrogen,
    Methane,
    Propane,
    /// As one substance, C12H23, already vapour: what it takes to boil it, some
    /// 0.3 MJ/kg, comes from the gas around drops and is not in here.
    Kerosene,
}

impl Fuel {
    pub const ALL: [Fuel; 4] = [Fuel::Hydrogen, Fuel::Methane, Fuel::Propane, Fuel::Kerosene];

    pub fn gas(self) -> Gas {
        match self {
            Fuel::Hydrogen => Gas::Hydrogen,
            Fuel::Methane => Gas::Methane,
            Fuel::Propane => Gas::Propane,
            Fuel::Kerosene => Gas::Kerosene,
        }
    }

    /// mol of oxygen that burn one mol of it wholly.
    pub fn oxygen(self) -> f64 {
        let g = self.gas();
        g.atoms(Element::Carbon) + 0.25 * g.atoms(Element::Hydrogen)
    }

    /// kg of dry air that burn one kg of it wholly.
    pub fn air(self) -> f64 {
        let air = Mixture::air();
        self.oxygen() / air.get(Gas::Oxygen) * air.mass() / self.gas().mass()
    }

    /// The heat it gives when the water stays steam, J/kg at 25 °C.
    pub fn lower_heat(self) -> f64 {
        let fed = Mixture::of(&[(self.gas(), 1.0), (Gas::Oxygen, self.oxygen())]);
        (fed.enthalpy(USUAL) - burnt_wholly(&fed).enthalpy(USUAL)) / self.gas().mass()
    }

    /// The same when the water turns liquid, J/kg.
    pub fn upper_heat(self) -> f64 {
        // -285.83 kJ/mol: CODATA key values, 1989.
        let boils = Gas::Steam.enthalpy(USUAL) + 285_830.0;
        let water = 0.5 * self.gas().atoms(Element::Hydrogen);
        self.lower_heat() + water * boils / self.gas().mass()
    }
}

/// What a flame gets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feed {
    pub fuel: Fuel,
    /// Air given over the air that burns the fuel wholly.
    pub air_ratio: f64,
    /// Oxygen of the air by amount; `None`: that of dry air. The rest is what is
    /// left of dry air.
    pub oxygen: Option<f64>,
    /// K
    pub fuel_temperature: f64,
    pub air_temperature: f64,
    /// Share of the heat of the fuel that is given off while it burns, to walls or as
    /// light.
    pub lost: f64,
}

impl Feed {
    /// Dry air and fuel of 25 °C, nothing lost.
    pub fn new(fuel: Fuel, air_ratio: f64) -> Feed {
        Feed {
            fuel,
            air_ratio,
            oxygen: None,
            fuel_temperature: USUAL,
            air_temperature: USUAL,
            lost: 0.0,
        }
    }

    pub fn check(&self) -> Result<(), BurnError> {
        let good = |v: f64| v.is_finite() && v > 0.0;
        for (is_good, name) in [
            (good(self.air_ratio), "the air ratio"),
            (
                self.air_ratio * self.fuel.oxygen() >= self.fuel.gas().atoms(Element::Carbon) / 2.0,
                "the air ratio (with so little air soot is left, which is not computed)",
            ),
            (
                self.oxygen.is_none_or(|x| x > 0.0 && x <= 1.0),
                "the oxygen in the air",
            ),
            (
                self.fuel_temperature >= self.fuel.gas().lowest(),
                "the temperature of the fuel",
            ),
            (self.air_temperature >= 200.0, "the temperature of the air"),
            ((0.0..1.0).contains(&self.lost), "the share of heat lost"),
        ] {
            if !is_good {
                return Err(BurnError::BadInput(name));
            }
        }
        Ok(())
    }

    /// Of one mol.
    fn air(&self) -> Mixture {
        let air = Mixture::air();
        let Some(share) = self.oxygen else {
            return air;
        };
        let rest = (1.0 - share) / (1.0 - air.get(Gas::Oxygen));
        let mut out = Mixture::default().plus(&air, rest);
        out.mol[Gas::Oxygen as usize] = share;
        out
    }

    /// The air for one mol of fuel.
    pub fn air_given(&self) -> Mixture {
        let air = self.air();
        let needs = self.fuel.oxygen() / air.get(Gas::Oxygen);
        Mixture::default().plus(&air, needs * self.air_ratio)
    }

    /// One mol of fuel with its air.
    pub fn mixture(&self) -> Mixture {
        (self.air_given()).plus(&Mixture::of(&[(self.fuel.gas(), 1.0)]), 1.0)
    }

    /// What `mixture` holds when it burns, J: the heat lost is taken off.
    pub fn enthalpy(&self) -> f64 {
        let fuel = self.fuel.gas();
        fuel.enthalpy(self.fuel_temperature) + self.air_given().enthalpy(self.air_temperature)
            - self.lost * self.fuel.lower_heat() * fuel.mass()
    }

    /// The temperature of fuel and air when they are mixed and nothing burns, K.
    pub fn mixed_temperature(&self) -> Result<f64, BurnError> {
        let whole = Feed { lost: 0.0, ..*self };
        self.mixture().temperature(whole.enthalpy())
    }
}

/// `fed` with its carbon as carbon dioxide and its hydrogen as water. Where oxygen is
/// short, carbon monoxide is made first, then water, then carbon dioxide. With less
/// oxygen than carbon the rest of the carbon would be soot, which is not known here.
pub(crate) fn burnt_wholly(fed: &Mixture) -> Mixture {
    let [c, h, o, n, ar] = Element::ALL.map(|e| fed.atoms(e));
    // Each carbon atom takes one oxygen atom first.
    let one = c.min(o);
    let water = (0.5 * h).min(o - one);
    let two = one.min(o - one - water);
    let left = o - one - water - two;
    let mut out = Mixture::of(&[
        (Gas::CarbonDioxide, two),
        (Gas::CarbonMonoxide, one - two),
        (Gas::Steam, water),
        (Gas::Hydrogen, 0.5 * h - water),
        (Gas::Oxygen, 0.5 * left),
        (Gas::Nitrogen, 0.5 * n),
        (Gas::Argon, ar),
    ]);
    // Rounding may leave the smallest of negative amounts.
    for n in &mut out.mol {
        *n = n.max(0.0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lower and upper heats, MJ/kg, from the heats of formation of CODATA and the
    /// atoms: hydrogen 119.95 and 141.8, methane 50.0 and 55.5, propane 46.3 and 50.3.
    #[test]
    fn fuels_give_their_heat() {
        for (fuel, low, high, air) in [
            (Fuel::Hydrogen, 119.96, 141.79, 34.2),
            (Fuel::Methane, 50.03, 55.52, 17.2),
            (Fuel::Propane, 46.33, 50.33, 15.6),
        ] {
            assert!((fuel.lower_heat() * 1e-6 - low).abs() < 0.05, "{fuel:?}");
            assert!((fuel.upper_heat() * 1e-6 - high).abs() < 0.05, "{fuel:?}");
            assert!((fuel.air() - air).abs() < 0.15, "{fuel:?} {}", fuel.air());
        }
        // Kerosene of tanks: at least 42.8 MJ/kg, liquid; as vapour some 0.3 more.
        let kerosene = Fuel::Kerosene.lower_heat() * 1e-6;
        assert!((43.0..44.0).contains(&kerosene), "{kerosene}");
    }

    #[test]
    fn atoms_stay_when_a_gas_burns() {
        for ratio in [0.4, 0.8, 1.0, 1.7] {
            for fuel in Fuel::ALL {
                let fed = Feed::new(fuel, ratio).mixture();
                let burnt = burnt_wholly(&fed);
                for e in Element::ALL {
                    assert!((fed.atoms(e) - burnt.atoms(e)).abs() < 1e-9 * fed.amount());
                }
                assert!((fed.mass() - burnt.mass()).abs() < 1e-12);
                assert!(ratio < 1.0 || burnt.get(Gas::CarbonMonoxide) < 1e-9);
            }
        }
    }

    #[test]
    fn air_with_more_oxygen_is_less_air() {
        let mut feed = Feed::new(Fuel::Methane, 1.2);
        feed.oxygen = Some(1.0);
        let air = feed.air_given();
        assert!((air.amount() - 2.4).abs() < 1e-12);
        assert!((air.get(Gas::Oxygen) - 2.4).abs() < 1e-12);
    }

    #[test]
    fn bad_values_are_named() {
        let mut feed = Feed::new(Fuel::Propane, 0.0);
        assert_eq!(feed.check(), Err(BurnError::BadInput("the air ratio")));
        feed = Feed::new(Fuel::Kerosene, 1.0);
        feed.fuel_temperature = 250.0;
        assert!(feed.check().is_err());
        feed.fuel_temperature = 400.0;
        assert_eq!(feed.check(), Ok(()));
        let warm = feed.mixed_temperature().unwrap();
        assert!(warm > 298.15 && warm < 330.0, "{warm}");
    }
}
