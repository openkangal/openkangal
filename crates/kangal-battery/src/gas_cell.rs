// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cells whose hydrogen and oxygen come from outside (docs/design/gas-cells.md): a fuel cell
//! with a membrane, and the electrolyser that runs the other way. The voltage without loss, less
//! what the slow side, the membrane, the contacts and the supply of oxygen take. Currents for
//! each cm² of the cell, A; pressures in Pa, K, V.
//!
//! The side of the hydrogen is some ten million times as fast and left out: a few mV at
//! 1 A/cm² with the usual platinum.

mod along;
#[cfg(test)]
mod tests;

pub use along::{along, Along, Fed, PIECES};

use crate::BatteryError;

/// C/mol
pub const FARADAY: f64 = 96_485.332;
/// J/(mol K)
const R: f64 = 8.314_46;
/// Pa
const ATM: f64 = 101_325.0;
/// Of hydrogen that becomes liquid water, over two charges, V: 285.83 kJ/mol.
pub const WHOLE: f64 = 285_830.0 / (2.0 * FARADAY);
/// kg/mol
pub const HYDROGEN: f64 = 2.015_88e-3;
pub const WATER: f64 = 18.015_28e-3;
/// Water for each acid group beside steam that is just saturated.
const SOAKED: f64 = 14.0;
/// Below it no water path goes through the membrane.
const LEADS: f64 = 0.634_4;

/// What the gas and the cell are like at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// K, 50 to 100 °C.
    pub temperature: f64,
    /// Of all gas on the side of the hydrogen and on that of the oxygen, Pa.
    pub pressures: [f64; 2],
    /// Oxygen in the dry gas of its side, by amount: 0.21 of air.
    pub oxygen: f64,
    /// Steam of both sides over that which saturates them.
    pub moist: f64,
}

/// The slow side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slow {
    /// Oxygen that becomes water on platinum: cm² of platinum for each cm² of the cell.
    Platinum(f64),
    /// Typed: A for each cm² of the cell at rest, and the share of the voltage that helps.
    Typed([f64; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GasCell {
    pub slow: Slow,
    /// Thickness of the membrane, cm.
    pub membrane: f64,
    /// Of the contacts, ohm cm².
    pub contact: f64,
    /// The current at which the oxygen no longer follows, A/cm²; `None`: it always does.
    pub most: Option<f64>,
}

/// What a voltage is made of, V.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parts {
    pub without_loss: f64,
    pub slow: f64,
    pub membrane: f64,
    pub contact: f64,
    pub supply: f64,
}

/// What saturates gas, Pa.
pub fn saturated(t: f64) -> f64 {
    (23.1963 - 3816.44 / (t - 46.13)).exp()
}

impl Place {
    pub fn check(&self) -> Result<(), BatteryError> {
        if !(323.0..=373.2).contains(&self.temperature) {
            let why = "The numbers of the membrane and of the steam hold from 50 to 100 °C.";
            return Err(BatteryError::Outside(why.to_owned()));
        }
        if !(self.oxygen > 0.0 && self.oxygen <= 1.0) {
            return BatteryError::input("The share of oxygen has no usable value.");
        }
        if !(0.0..=3.0).contains(&self.moist) {
            return BatteryError::input("The moisture of the gases has no usable value.");
        }
        let steam = self.moist.min(1.0) * saturated(self.temperature);
        match self.pressures.iter().all(|p| p.is_finite() && *p > steam) {
            true => Ok(()),
            false => BatteryError::input(
                "The pressure is not above that of the steam in the gas: no room is left for \
                 hydrogen and oxygen.",
            ),
        }
    }

    /// Hydrogen and oxygen, atm.
    fn gases(&self) -> [f64; 2] {
        let steam = self.moist.min(1.0) * saturated(self.temperature);
        let [hydrogen, air] = self.pressures.map(|p| (p - steam) / ATM);
        [hydrogen, self.oxygen * air]
    }

    /// V, when the water leaves as liquid.
    pub fn without_loss(&self) -> f64 {
        let [hydrogen, oxygen] = self.gases();
        let t = self.temperature;
        1.229 - 0.85e-3 * (t - 298.15) + 4.3085e-5 * t * (hydrogen.ln() + 0.5 * oxygen.ln())
    }

    /// Of the membrane, S/cm.
    pub fn leads(&self) -> Result<f64, BatteryError> {
        let a = self.moist;
        let water = match a < 1.0 {
            true => 0.043 + a * (17.81 + a * (-39.85 + a * 36.0)),
            false => SOAKED + 1.4 * (a - 1.0),
        };
        if water <= LEADS {
            let why = "The gases are so dry that the membrane does not conduct.";
            return Err(BatteryError::Outside(why.to_owned()));
        }
        Ok((0.005139 * water - 0.00326) * (1268.0 * (1.0 / 303.0 - 1.0 / self.temperature)).exp())
    }
}

/// `R T / F`, V.
fn thermal(t: f64) -> f64 {
    R * t / FARADAY
}

impl GasCell {
    pub fn check(&self) -> Result<(), BatteryError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        let slow = match self.slow {
            Slow::Platinum(area) => good(area),
            Slow::Typed([rest, helps]) => good(rest) && good(helps) && helps <= 2.0,
        };
        let contact = self.contact >= 0.0 && self.contact.is_finite();
        match slow && good(self.membrane) && contact && self.most.is_none_or(good) {
            true => Ok(()),
            false => BatteryError::input("The numbers of the cell have no usable value."),
        }
    }

    /// The current at rest, A/cm², and the share of the voltage that helps.
    fn rest(&self, place: &Place) -> [f64; 2] {
        match self.slow {
            Slow::Typed(own) => own,
            Slow::Platinum(area) => {
                let [_, oxygen] = place.gases();
                let warm = (67_000.0 / R * (1.0 / 353.15 - 1.0 / place.temperature)).exp();
                [area * 2.45e-8 * oxygen.powf(0.54) * warm, 1.0]
            }
        }
    }

    /// The parts at `current`, A/cm². `None`: the oxygen does not follow so much.
    pub fn parts(&self, place: &Place, current: f64) -> Result<Option<Parts>, BatteryError> {
        let [rest, helps] = self.rest(place);
        let warm = thermal(place.temperature);
        let supply = match self.most {
            None => 0.0,
            Some(most) if current >= most => return Ok(None),
            Some(most) => 0.25 * warm * (1.0 + 1.0 / helps) * -(-current / most).ln_1p(),
        };
        Ok(Some(Parts {
            without_loss: place.without_loss(),
            slow: warm / helps * (current / (2.0 * rest)).asinh(),
            membrane: current * self.membrane / place.leads()?,
            contact: current * self.contact,
            supply,
        }))
    }
}

impl Parts {
    pub fn lost(&self) -> f64 {
        self.slow + self.membrane + self.contact + self.supply
    }

    /// Of a cell that gives a current.
    pub fn gives(&self) -> f64 {
        self.without_loss - self.lost()
    }

    /// Of a cell that takes one and makes hydrogen.
    pub fn takes(&self) -> f64 {
        self.without_loss + self.lost()
    }
}

/// kWh for a kilogram of hydrogen at the voltage `each`, when all current makes gas.
pub fn work_for_hydrogen(each: f64) -> f64 {
    each * 2.0 * FARADAY / (3.6e6 * HYDROGEN)
}

/// mol/s of hydrogen that `current` A take or make in `cells` behind each other.
pub fn hydrogen(current: f64, cells: f64) -> f64 {
    current * cells / (2.0 * FARADAY)
}
