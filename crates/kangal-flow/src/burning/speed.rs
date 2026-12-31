// SPDX-License-Identifier: AGPL-3.0-or-later
//! How fast the gases of a cell burn: as fast as eddies mix them (Magnussen and
//! Hjertager 1977), and no faster than they react.

use super::blend::{Blend, Parts};
use super::Burning;
use kangal_burn::{reactions, Element, Fuel, Gas, Mixture, Reaction, Steps, R};

/// How many times an eddy mixes its gases while it dies away: the first constant of
/// Magnussen and Hjertager. Their second, which holds a flame back where there is no
/// smoke yet, is left out: rates do that better.
const MIXES: f64 = 4.0;
/// Of the energy of the fluctuations over their rate `omega`.
const DIES: f64 = 0.09;
/// Without eddies gases that meet burn at once: a time below all others, s.
const AT_ONCE: f64 = 1e-6;
/// Amounts, kg in a kg, below which speeds are taken for this amount.
const LITTLE: f64 = 1e-7;

/// kg burn in a m³ and second: `by` times what there is above `floor`, which for want
/// of oxygen stays. Below it, where a round burnt too much, it is less than nothing: that
/// comes back.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Burns {
    pub by: f64,
    pub floor: f64,
}

impl Burns {
    pub fn of(&self, amount: f64) -> f64 {
        self.by * (amount - self.floor)
    }
}

/// Of one cell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Speeds {
    pub fuel: Burns,
    pub monoxide: Burns,
    /// Carbon monoxide that the heat makes of carbon dioxide, kg/(m³ s).
    pub back: f64,
}

pub(crate) struct Chemistry {
    steps: Option<Vec<Reaction>>,
    /// Carbon monoxide on the way.
    pub two: bool,
    fuel: Fuel,
    /// kg of oxygen for a kg of fuel in the first step.
    needs: f64,
    /// kg of carbon monoxide the first step makes of a kg of fuel.
    pub makes: f64,
    /// J that a kg gives.
    pub heat: [f64; 2],
}

/// The state of a cell that speeds depend on.
pub(crate) struct Here<'a> {
    pub parts: &'a Parts,
    pub mixture: &'a Mixture,
    /// [`Blend::oxygen_left`].
    pub oxygen: f64,
    pub t: f64,
    pub density: f64,
    /// How fast fluctuations die away, 1/s; `None` without eddies.
    pub omega: Option<f64>,
}

impl Chemistry {
    pub fn new(b: &Burning, blend: &Blend) -> Chemistry {
        let two = b.steps == Some(Steps::Two);
        let molar = b.fuel.gas().mass();
        let oxygen = if two { blend.least } else { blend.whole };
        let monoxide = b.fuel.gas().atoms(Element::Carbon) * Gas::CarbonMonoxide.mass() / molar;
        let burns = Mixture::of(&[(Gas::CarbonMonoxide, 1.0), (Gas::Oxygen, 0.5)]);
        let gives = burns.enthalpy(298.15) - Gas::CarbonDioxide.enthalpy(298.15);
        Chemistry {
            steps: b.steps.and_then(|s| reactions(b.fuel, s)),
            two,
            fuel: b.fuel,
            needs: oxygen * Gas::Oxygen.mass() / molar,
            makes: if two { monoxide } else { 0.0 },
            heat: [b.fuel.lower_heat(), gives / Gas::CarbonMonoxide.mass()],
        }
    }

    /// `lit`: the rates are left aside, so that a flame begins.
    pub fn speeds(&self, h: &Here, lit: bool) -> Speeds {
        let mixes = h.omega.map(|o| MIXES * DIES * o * h.density);
        let steps = self.steps.as_ref().filter(|_| !lit);
        let fastest = match (mixes, steps) {
            (Some(by), _) => by,
            (None, Some(_)) => f64::INFINITY,
            (None, None) => h.density / AT_ONCE,
        };
        let floor = |amount: f64, needs: f64| (amount - h.oxygen / needs).max(0.0);
        let burns = |step: usize, g: Gas, amount: f64, floor: f64| {
            let by = match steps.and_then(|s| s.get(step)) {
                None => fastest,
                Some(r) => {
                    let there = (amount - floor).max(LITTLE);
                    let all = h.mixture.amount() * h.density;
                    let mut held = h.mixture.mol.map(|n| n * h.density);
                    held[g as usize] = held[g as usize].max(LITTLE * h.density / g.mass());
                    (r.speed.at(&held, all, h.t) * g.mass() / there).min(fastest)
                }
            };
            Burns { by, floor }
        };
        let own = floor(h.parts.unburnt, self.needs);
        let fuel = burns(0, self.fuel.gas(), h.parts.unburnt, own);
        if !self.two {
            return Speeds {
                fuel,
                ..Speeds::default()
            };
        }
        let needs = 0.5 * Gas::Oxygen.mass() / Gas::CarbonMonoxide.mass();
        let left = floor(h.parts.monoxide, needs);
        let monoxide = burns(1, Gas::CarbonMonoxide, h.parts.monoxide, left);
        let dioxide = h.mixture.get(Gas::CarbonDioxide) * h.density;
        let back = (steps.and_then(|s| s[1].back.as_ref())).map_or(0.0, |b| {
            let by = b.factor * (-b.energy / (R * h.t)).exp();
            by.min(fastest / h.density) * dioxide * Gas::CarbonMonoxide.mass()
        });
        Speeds {
            fuel,
            monoxide,
            back,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speeds(steps: Option<Steps>, t: f64, omega: Option<f64>, stream: f64) -> Speeds {
        let burning = Burning {
            steps,
            ..Burning::new(Fuel::Methane)
        };
        let blend = Blend::new(&burning);
        let parts = Parts {
            stream,
            unburnt: stream,
            monoxide: 0.0,
        };
        let mixture = blend.mixture(&parts);
        let here = Here {
            parts: &parts,
            mixture: &mixture,
            oxygen: blend.oxygen_left(&parts),
            t,
            density: mixture.density(t, 101_325.0),
            omega,
        };
        Chemistry::new(&burning, &blend).speeds(&here, false)
    }

    #[test]
    fn eddies_hold_the_hot_and_rates_the_cold() {
        let mixed = speeds(None, 1800.0, Some(100.0), 0.05);
        let hot = speeds(Some(Steps::One), 1800.0, Some(100.0), 0.05);
        assert_eq!(mixed, hot);
        let cold = speeds(Some(Steps::One), 400.0, Some(100.0), 0.05);
        assert!(cold.fuel.by < 1e-9 * mixed.fuel.by);
    }

    /// 1 kg of methane needs 3.989 kg of oxygen.
    #[test]
    fn fuel_without_oxygen_stays() {
        let s = speeds(None, 1500.0, None, 0.2);
        let oxygen = 0.8 * 0.21 * 31.9988 / 28.969;
        assert!(
            (s.fuel.floor - (0.2 - oxygen / 3.989)).abs() < 1e-3,
            "{s:?}"
        );
        let lean = speeds(None, 1500.0, None, 0.03);
        assert_eq!(lean.fuel.floor, 0.0);
    }

    /// The place of the floor does not depend on how much a round has burnt.
    #[test]
    fn what_a_round_burnt_too_much_comes_back() {
        let blend = Blend::new(&Burning::new(Fuel::Methane));
        let floor = |unburnt: f64| {
            let parts = Parts {
                stream: 0.12,
                unburnt,
                monoxide: 0.0,
            };
            let here = Here {
                parts: &parts,
                mixture: &blend.mixture(&parts),
                oxygen: blend.oxygen_left(&parts),
                t: 1500.0,
                density: 0.2,
                omega: None,
            };
            let c = Chemistry::new(&Burning::new(Fuel::Methane), &blend);
            c.speeds(&here, false).fuel.floor
        };
        assert!((floor(0.0) - floor(0.12)).abs() < 1e-12);
        assert!(floor(0.0) > 0.06);
    }

    /// Carbon monoxide gives 10.1 MJ/kg.
    #[test]
    fn two_steps_give_the_same_heat_as_one() {
        let b = Burning {
            steps: Some(Steps::Two),
            ..Burning::new(Fuel::Methane)
        };
        let c = Chemistry::new(&b, &Blend::new(&b));
        assert!((c.heat[1] * 1e-6 - 10.1).abs() < 0.02);
        assert!((c.makes - 28.0104 / 16.0428).abs() < 1e-3);
    }
}
