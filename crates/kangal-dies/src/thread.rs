// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thread of a plain liquid drawn from one speed to another, without weight and
//! cooling: its speed grows as a power of the ratio along the way.

use crate::{positive, DieError};

/// Drawn further than this a thread whose speed is held at the end swings by itself.
pub const SWINGS: f64 = 20.218;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thread {
    /// MPa·s.
    pub viscosity: f64,
    /// mm³/s.
    pub flow: f64,
    /// mm.
    pub long: f64,
    /// At the beginning, mm/s, and how many times as fast it is at the end.
    pub speed: f64,
    pub drawn: f64,
}

impl Thread {
    pub fn check(&self) -> Result<(), DieError> {
        positive(self.viscosity, "the viscosity")?;
        positive(self.flow, "the flow")?;
        positive(self.long, "the length")?;
        positive(self.speed, "the speed")?;
        match self.drawn > 1.0 && self.drawn.is_finite() {
            true => Ok(()),
            false => Err(DieError::Value("a thread that is not drawn")),
        }
    }

    /// N.
    pub fn force(&self) -> f64 {
        3.0 * self.viscosity * self.flow * self.drawn.ln() / self.long
    }

    /// The speed after the part `z` of the way, mm/s.
    pub fn speed_at(&self, z: f64) -> f64 {
        self.speed * self.drawn.powf(z)
    }

    /// Across the round thread there, mm.
    pub fn across_at(&self, z: f64) -> f64 {
        (4.0 * self.flow / (std::f64::consts::PI * self.speed_at(z))).sqrt()
    }

    /// The pull in it there, MPa.
    pub fn stress_at(&self, z: f64) -> f64 {
        self.force() * self.speed_at(z) / self.flow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_pulls_as_the_formula_says() {
        let own = Thread {
            viscosity: 0.001,
            flow: 10.0,
            long: 1000.0,
            speed: 5.0,
            drawn: 10.0,
        };
        own.check().unwrap();
        assert!((own.force() - 6.907_755e-5).abs() < 1e-10);
        assert!((own.speed_at(1.0) - 50.0).abs() < 1e-9);
        // The pull is three times the viscosity times how fast it stretches.
        let stretch = own.speed_at(0.5) * own.drawn.ln() / own.long;
        assert!((own.stress_at(0.5) / (3.0 * 0.001 * stretch) - 1.0).abs() < 1e-12);
        assert!(Thread { drawn: 0.5, ..own }.check().is_err());
    }
}
