// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the gas of a cell is made of, told by three amounts: how much of it came in
//! with the fuel, how much of the fuel is not burnt yet, and how much is carbon
//! monoxide. All else follows from the atoms.

use super::Burning;
use kangal_burn::{Element, Fuel, Gas, Mixture};

/// kg in a kg of the gas.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Parts {
    /// Of what entered as the stream of fuel, burnt or not.
    pub stream: f64,
    pub unburnt: f64,
    pub monoxide: f64,
}

pub(crate) struct Blend {
    pub fuel: Fuel,
    /// kg of fuel in a kg of its stream.
    share: f64,
    /// mol in a kg.
    idle: f64,
    air: Mixture,
    /// mol of oxygen for a mol of fuel: wholly, and to carbon monoxide only.
    pub whole: f64,
    pub least: f64,
}

impl Blend {
    pub fn new(b: &Burning) -> Blend {
        let dry = Mixture::air();
        let rest = (1.0 - b.oxygen) / (1.0 - dry.get(Gas::Oxygen));
        let mut air = Mixture::default().plus(&dry, rest);
        air.mol[Gas::Oxygen as usize] = b.oxygen;
        let whole = b.fuel.oxygen();
        Blend {
            fuel: b.fuel,
            share: 1.0 - b.idle,
            idle: b.idle / Gas::Nitrogen.mass(),
            air: Mixture::default().plus(&air, 1.0 / air.mass()),
            whole,
            least: whole - 0.5 * b.fuel.gas().atoms(Element::Carbon),
        }
    }

    /// kg of fuel, burnt or not, in a kg of gas.
    pub fn supplied(&self, stream: f64) -> f64 {
        self.share * stream.clamp(0.0, 1.0)
    }

    /// kg of oxygen that is left in a kg. Less than none where the rounds have burnt more
    /// than there was oxygen for.
    pub fn oxygen_left(&self, p: &Parts) -> f64 {
        let stream = p.stream.clamp(0.0, 1.0);
        let burnt = (self.supplied(stream) - p.unburnt) / self.fuel.gas().mass();
        let monoxide = p.monoxide / Gas::CarbonMonoxide.mass();
        let came = (1.0 - stream) * self.air.get(Gas::Oxygen);
        (came - burnt * self.whole + 0.5 * monoxide) * Gas::Oxygen.mass()
    }

    /// The gases in a kg. What does not fit together, as the rounds may leave it, is
    /// brought to the nearest that does: no more burns than there is oxygen for.
    pub fn mixture(&self, p: &Parts) -> Mixture {
        let stream = p.stream.clamp(0.0, 1.0);
        let supplied = self.supplied(stream);
        let mut out = Mixture::default().plus(&self.air, 1.0 - stream);
        let oxygen = out.get(Gas::Oxygen);
        let molar = self.fuel.gas().mass();
        let burnt = ((supplied - p.unburnt.max(0.0)) / molar)
            .max(0.0)
            .min(oxygen / self.least);
        let carbon = self.fuel.gas().atoms(Element::Carbon) * burnt;
        let monoxide = (p.monoxide / Gas::CarbonMonoxide.mass())
            .max(2.0 * (burnt * self.whole - oxygen))
            .clamp(0.0, carbon);
        let mut put = |g: Gas, mol: f64| out.mol[g as usize] = mol.max(0.0);
        put(self.fuel.gas(), supplied / molar - burnt);
        put(Gas::CarbonMonoxide, monoxide);
        put(Gas::CarbonDioxide, carbon - monoxide);
        let hydrogen = self.fuel.gas().atoms(Element::Hydrogen);
        put(Gas::Steam, 0.5 * hydrogen * burnt);
        put(Gas::Oxygen, oxygen - burnt * self.whole + 0.5 * monoxide);
        out.mol[Gas::Nitrogen as usize] += stream * self.idle;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kilogram_stays_one() {
        for fuel in Fuel::ALL {
            let blend = Blend::new(&Burning {
                idle: 0.1,
                oxygen: 0.23,
                ..Burning::new(fuel)
            });
            for stream in [0.0, 0.02, 0.06, 0.4, 1.0] {
                for unburnt in [0.0, 0.5, 1.0].map(|v| v * blend.supplied(stream)) {
                    for monoxide in [0.0, 0.05, 1.0] {
                        let parts = Parts {
                            stream,
                            unburnt,
                            monoxide,
                        };
                        let m = blend.mixture(&parts);
                        assert!((m.mass() - 1.0).abs() < 1e-9, "{fuel:?} {parts:?}");
                        assert!(m.mol.iter().all(|n| *n >= 0.0));
                    }
                }
            }
        }
    }

    #[test]
    fn nothing_burns_without_air() {
        let blend = Blend::new(&Burning::new(Fuel::Methane));
        let parts = Parts {
            stream: 1.0,
            ..Parts::default()
        };
        let m = blend.mixture(&parts);
        assert!((m.get(Gas::Methane) * Gas::Methane.mass() - 1.0).abs() < 1e-12);
    }
}
