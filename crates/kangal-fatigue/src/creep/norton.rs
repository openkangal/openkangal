// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep strain: `A s^n exp(-Q / (R T)) t^p` (Norton for `p = 1`, with
//! Bailey's time exponent for the first, slowing part of creep).

use super::least_squares::fit;
use super::Origin;
use crate::error::{positive, FatigueError};

/// J/(mol K).
const GAS: f64 = 8.314_462_618;

#[derive(Clone, Debug, PartialEq)]
pub struct Norton {
    /// `ln A`, with the stress in MPa and the time in hours.
    pub log_factor: f64,
    /// n.
    pub stress_exponent: f64,
    /// Q, J/mol.
    pub activation: f64,
    /// p, above 0 up to 1; 1: a constant rate.
    pub time_exponent: f64,
    pub origin: Origin,
}

/// A smallest creep rate from a test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RateTest {
    /// K.
    pub temperature: f64,
    /// MPa.
    pub stress: f64,
    /// Strain in one hour.
    pub rate: f64,
}

impl Norton {
    /// The constant rate that fits the logarithms of the tests best. Needs
    /// two or more temperatures and stresses.
    pub fn fitted(tests: &[RateTest], origin: Origin) -> Result<Norton, FatigueError> {
        for t in tests {
            positive(t.temperature, "the temperature of a creep test, in kelvin")?;
            positive(t.stress, "the stress of a creep test")?;
            positive(t.rate, "the creep rate of a test")?;
        }
        let row = |t: &RateTest| [1.0, t.stress.ln(), -1.0 / (GAS * t.temperature)];
        let rows: Vec<[f64; 3]> = tests.iter().map(row).collect();
        let values: Vec<f64> = tests.iter().map(|t| t.rate.ln()).collect();
        let [log_factor, stress_exponent, activation] = fit(&rows, &values).ok_or(
            FatigueError::BadInput("creep rates at two or more temperatures and stresses"),
        )?;
        let out = Norton {
            log_factor,
            stress_exponent,
            activation,
            time_exponent: 1.0,
            origin,
        };
        out.check()?;
        Ok(out)
    }

    pub(super) fn check(&self) -> Result<(), FatigueError> {
        positive(self.stress_exponent, "the stress exponent of creep")?;
        positive(self.activation, "the activation energy of creep")?;
        positive(self.time_exponent, "the time exponent of creep")?;
        if self.time_exponent > 1.0 || !self.log_factor.is_finite() {
            return Err(FatigueError::BadInput(
                "a creep law with a time exponent up to 1",
            ));
        }
        Ok(())
    }

    /// The strain after the first hour.
    fn first_hour(&self, stress: f64, temperature: f64) -> f64 {
        (self.log_factor + self.stress_exponent * stress.ln()
            - self.activation / (GAS * temperature))
            .exp()
    }

    /// The creep strain after `hours` at a constant stress and temperature.
    pub fn strain(&self, stress: f64, temperature: f64, hours: f64) -> f64 {
        self.after(0.0, stress, temperature, hours)
    }

    /// The creep strain after `hours` more, from `strain` on: the material
    /// remembers the strain, not the time (strain hardening).
    pub fn after(&self, strain: f64, stress: f64, temperature: f64, hours: f64) -> f64 {
        if stress <= 0.0 || hours <= 0.0 {
            return strain;
        }
        let (k, p) = (self.first_hour(stress, temperature), self.time_exponent);
        if k <= 0.0 {
            return strain;
        }
        k * ((strain / k).powf(1.0 / p) + hours).powf(p)
    }

    /// Hours to a creep strain at a constant stress and temperature.
    pub fn hours_to(&self, strain: f64, stress: f64, temperature: f64) -> f64 {
        if stress <= 0.0 {
            return f64::INFINITY;
        }
        (strain / self.first_hour(stress, temperature)).powf(1.0 / self.time_exponent)
    }
}
