// SPDX-License-Identifier: AGPL-3.0-or-later
//! The gas in a cylinder, for one kilogram: energy, entropy and pressure from one set of
//! numbers, so that both gases of a zone can be mixed by adding them.

use crate::equilibrium::at_temperature;
use crate::gas::{HOTTEST, MEET, R};
use crate::{BurnError, Feed, Mixture};

/// Pa the entropies count from.
pub(super) const BAR: f64 = 1e5;
/// Below it burnt gas no longer changes, K, and the pressure its make-up is told at then.
pub(super) const STILL: f64 = 1700.0;
const PRESSED: f64 = 2e6;

/// The heat capacity is a₀ + a₁T + … + a₄T⁴, J/(kg K), below and above [`MEET`]; a₅ belongs to
/// the enthalpy, which has the heats of formation in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stuff {
    /// J/(kg K)
    pub r: f64,
    numbers: [[f64; 6]; 2],
}

impl Stuff {
    pub fn of(mixture: &Mixture) -> Stuff {
        Stuff {
            r: mixture.amount() * R / mixture.mass(),
            numbers: mixture.heat_numbers(),
        }
    }

    /// One heat capacity for all temperatures: `heats` is that at constant pressure over that at
    /// constant volume, `holds` J/kg are given off when it burns.
    pub fn plain(r: f64, heats: f64, holds: f64) -> Stuff {
        let own = [heats * r / (heats - 1.0), 0.0, 0.0, 0.0, 0.0, holds];
        Stuff {
            r,
            numbers: [own; 2],
        }
    }

    /// With `part` of `other` in it, by mass.
    pub fn with(&self, other: &Stuff, part: f64) -> Stuff {
        let of = |a: f64, b: f64| (1.0 - part) * a + part * b;
        let mut out = *self;
        out.r = of(self.r, other.r);
        for (own, add) in out.numbers.iter_mut().zip(&other.numbers) {
            for (a, b) in own.iter_mut().zip(add) {
                *a = of(*a, *b);
            }
        }
        out
    }

    fn at(&self, t: f64) -> &[f64; 6] {
        &self.numbers[usize::from(t >= MEET)]
    }

    /// At constant pressure, J/(kg K).
    pub fn capacity(&self, t: f64) -> f64 {
        let a = self.at(t);
        a[0] + t * (a[1] + t * (a[2] + t * (a[3] + t * a[4])))
    }

    /// The heat capacity at constant pressure over that at constant volume.
    pub fn heats(&self, t: f64) -> f64 {
        let own = self.capacity(t);
        own / (own - self.r)
    }

    /// J/kg
    pub fn enthalpy(&self, t: f64) -> f64 {
        let a = self.at(t);
        a[5] + t * (a[0] + t * (a[1] / 2.0 + t * (a[2] / 3.0 + t * (a[3] / 4.0 + t * a[4] / 5.0))))
    }

    /// J/kg
    pub fn energy(&self, t: f64) -> f64 {
        self.enthalpy(t) - self.r * t
    }

    /// From any one state on, J/(kg K).
    pub fn entropy(&self, t: f64, pressure: f64) -> f64 {
        let of = |a: &[f64; 6], t: f64| {
            a[0] * t.ln() + t * (a[1] + t * (a[2] / 2.0 + t * (a[3] / 3.0 + t * a[4] / 4.0)))
        };
        let [cold, hot] = &self.numbers;
        let warm = match t < MEET {
            true => of(cold, t),
            false => of(hot, t) - of(hot, MEET) + of(cold, MEET),
        };
        warm - self.r * (pressure / BAR).ln()
    }

    /// Where `of` comes to `wanted`, with its slope; all here grow with the temperature.
    fn sought(wanted: f64, of: impl Fn(f64) -> [f64; 2]) -> Result<f64, BurnError> {
        let (mut low, mut high) = (50.0, 2.0 * HOTTEST);
        let mut t = 1000.0;
        for _ in 0..200 {
            let [is, slope] = of(t);
            match is > wanted {
                true => high = t,
                false => low = t,
            }
            let next = t - (is - wanted) / slope;
            // Halved where the slope leads out of it, and for what is no number.
            let next = match next > low && next < high {
                true => next,
                false => 0.5 * (low + high),
            };
            if (next - t).abs() < 1e-12 * t {
                return match (100.0..HOTTEST).contains(&next) {
                    true => Ok(next),
                    false => Err(BurnError::OutOfRange),
                };
            }
            t = next;
        }
        // Halved to the end of what a number can tell.
        match high - low < 1e-9 * t && (100.0..HOTTEST).contains(&t) {
            true => Ok(t),
            false => Err(BurnError::OutOfRange),
        }
    }

    /// The temperature at which it holds `energy`, J/kg.
    pub fn warm_with(&self, energy: f64) -> Result<f64, BurnError> {
        Stuff::sought(energy, |t| [self.energy(t), self.capacity(t) - self.r])
    }

    /// The temperature at which it holds `enthalpy`, J/kg.
    pub fn warm_holding(&self, enthalpy: f64) -> Result<f64, BurnError> {
        Stuff::sought(enthalpy, |t| [self.enthalpy(t), self.capacity(t)])
    }

    /// The temperature of the state with this entropy and pressure.
    pub fn warm_at(&self, entropy: f64, pressure: f64) -> Result<f64, BurnError> {
        Stuff::sought(entropy, |t| {
            [self.entropy(t, pressure), self.capacity(t) / t]
        })
    }
}

/// What enters the cylinder, and what it burns to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Charge {
    pub fresh: Stuff,
    /// Burnt, as it is once it no longer changes.
    pub burnt: Stuff,
    /// Of the fuel in a kilogram that enters, J: with the water left as steam.
    pub heat: f64,
    /// Fuel in a kilogram that enters, kg.
    pub fuel: f64,
    /// A kilogram that enters by its gases, mol. `None`: a gas with one heat capacity.
    pub gases: Option<Mixture>,
}

impl Charge {
    /// Fuel and air mixed before the cylinder. Its temperatures do not count.
    pub fn of(feed: &Feed) -> Result<Charge, BurnError> {
        feed.check()?;
        let all = feed.mixture();
        let one = Mixture::default().plus(&all, 1.0 / all.mass());
        let fuel = feed.fuel.gas().mass() / all.mass();
        // With too little air what is burnt is that of the fuel all the same: the heat that the
        // smoke still holds is told as going out with it.
        Ok(Charge {
            fresh: Stuff::of(&one),
            burnt: Stuff::of(&at_temperature(&one, STILL, PRESSED)?.mixture),
            heat: fuel * feed.fuel.lower_heat(),
            fuel,
            gases: Some(one),
        })
    }

    /// One heat capacity for all gas, for closed answers.
    pub fn plain(r: f64, heats: f64, heat: f64) -> Charge {
        Charge {
            fresh: Stuff::plain(r, heats, heat),
            burnt: Stuff::plain(r, heats, 0.0),
            heat,
            fuel: 0.0,
            gases: None,
        }
    }
}
