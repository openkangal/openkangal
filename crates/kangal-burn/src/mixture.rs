// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several gases together, as ideal ones.

use crate::gas::{Element, Gas, HOTTEST, R};
use crate::BurnError;

/// So many mol of each gas, by [`Gas::ALL`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mixture {
    pub mol: [f64; Gas::COUNT],
}

impl Mixture {
    pub fn of(parts: &[(Gas, f64)]) -> Mixture {
        let mut out = Mixture::default();
        for (g, n) in parts {
            out.mol[*g as usize] += n;
        }
        out
    }

    /// One mol of dry air: 78 % nitrogen, 21 % oxygen, 1 % argon.
    pub fn air() -> Mixture {
        Mixture::of(&[
            (Gas::Nitrogen, 0.78),
            (Gas::Oxygen, 0.21),
            (Gas::Argon, 0.01),
        ])
    }

    pub fn get(&self, of: Gas) -> f64 {
        self.mol[of as usize]
    }

    pub fn parts(&self) -> impl Iterator<Item = (Gas, f64)> + '_ {
        Gas::ALL.into_iter().zip(self.mol).filter(|(_, n)| *n > 0.0)
    }

    pub fn plus(&self, other: &Mixture, times: f64) -> Mixture {
        let mut out = *self;
        for (a, b) in out.mol.iter_mut().zip(other.mol) {
            *a += b * times;
        }
        out
    }

    fn sum(&self, of: impl Fn(Gas) -> f64) -> f64 {
        self.parts().map(|(g, n)| n * of(g)).sum()
    }

    /// mol
    pub fn amount(&self) -> f64 {
        self.sum(|_| 1.0)
    }

    /// kg
    pub fn mass(&self) -> f64 {
        self.sum(Gas::mass)
    }

    pub fn atoms(&self, of: Element) -> f64 {
        self.sum(|g| g.atoms(of))
    }

    /// Of the amount.
    pub fn share(&self, of: Gas) -> f64 {
        self.get(of) / self.amount()
    }

    /// J/K at constant pressure, when no gas turns into another.
    pub fn heat_capacity(&self, t: f64) -> f64 {
        self.sum(|g| g.heat_capacity(t))
    }

    /// Of one kilogram, below and above [`crate::MEET`]: the heat capacity is
    /// a₀ + a₁T + … + a₄T⁴, J/(kg K), the enthalpy with the heats of formation is its
    /// integral and a₅, J/kg. For who asks for one mixture very often.
    pub fn heat_numbers(&self) -> [[f64; 6]; 2] {
        let mut out = [[0.0; 6]; 2];
        for (g, n) in self.parts() {
            for (sum, own) in out.iter_mut().zip(g.both()) {
                for (s, a) in sum.iter_mut().zip(own) {
                    *s += n * R / self.mass() * a;
                }
            }
        }
        out
    }

    /// J, with the heats of formation.
    pub fn enthalpy(&self, t: f64) -> f64 {
        self.sum(|g| g.enthalpy(t))
    }

    /// kg/m³
    pub fn density(&self, t: f64, pressure: f64) -> f64 {
        self.mass() * pressure / (self.amount() * R * t)
    }

    /// The lowest temperature the data of all its gases hold for, K.
    pub fn lowest(&self) -> f64 {
        self.parts()
            .map(|(g, _)| g.lowest())
            .fold(0.0, kangal_field::larger)
    }

    /// The temperature at which it holds `enthalpy`, J.
    pub fn temperature(&self, enthalpy: f64) -> Result<f64, BurnError> {
        let (mut low, mut high) = (self.lowest(), HOTTEST);
        // Also ends here for what is no number, and for no gas at all.
        let reached = enthalpy >= self.enthalpy(low) && enthalpy <= self.enthalpy(high);
        if !(reached && self.amount() > 0.0) {
            return Err(BurnError::OutOfRange);
        }
        let mut t = 0.5 * (low + high);
        // Newton's steps, halved ranges where they lead out.
        for _ in 0..200 {
            let off = self.enthalpy(t) - enthalpy;
            if off > 0.0 {
                high = t;
            } else {
                low = t;
            }
            let next = t - off / self.heat_capacity(t);
            let next = if next > low && next < high {
                next
            } else {
                0.5 * (low + high)
            };
            if (next - t).abs() < 1e-9 * t {
                return Ok(next);
            }
            t = next;
        }
        Err(BurnError::NotSettled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_and_what_is_no_number_have_no_temperature() {
        let none = Mixture::default();
        assert_eq!(none.temperature(0.0), Err(BurnError::OutOfRange));
        assert_eq!(none.temperature(f64::NAN), Err(BurnError::OutOfRange));
    }

    #[test]
    fn a_kilogram_by_its_numbers() {
        let air = Mixture::air();
        let [cold, hot] = air.heat_numbers();
        for (a, t) in [(cold, 400.0f64), (hot, 1600.0)] {
            let sum = |of: &dyn Fn(i32) -> f64| (0..5).map(|i| a[i as usize] * of(i)).sum::<f64>();
            let cp = sum(&|i| t.powi(i));
            let h = a[5] + sum(&|i| t.powi(i + 1) / f64::from(i + 1));
            assert!((cp * air.mass() / air.heat_capacity(t) - 1.0).abs() < 1e-12);
            assert!((h * air.mass() - air.enthalpy(t)).abs() < 1e-6);
        }
    }

    #[test]
    fn the_temperature_belongs_to_the_enthalpy() {
        let air = Mixture::air();
        for t in [250.0, 999.9, 1000.1, 2500.0, 5900.0] {
            assert!((air.temperature(air.enthalpy(t)).unwrap() - t).abs() < 1e-5);
        }
        assert_eq!(air.temperature(-1e6), Err(BurnError::OutOfRange));
    }

    #[test]
    fn air_weighs_what_it_does() {
        let air = Mixture::air();
        assert!((air.mass() - 28.97e-3).abs() < 2e-5);
        // Ideal gas at 0 °C and 1 atm.
        assert!((air.density(273.15, 101_325.0) - 1.2925).abs() < 1e-3);
        // Per kg at 300 K.
        assert!((air.heat_capacity(300.0) / air.mass() - 1005.0).abs() < 3.0);
    }
}
