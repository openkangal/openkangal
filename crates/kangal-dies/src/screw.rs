// SPDX-License-Identifier: AGPL-3.0-or-later
//! The metering zone of a screw in its barrel: the barrel drags the melt along the
//! channel, the pressure ahead pushes it back. A plain liquid in a shallow channel, and
//! nothing over the flights.

use crate::{positive, DieError};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screw {
    /// Bore of the barrel, mm.
    pub barrel: f64,
    /// Depth of the channel, mm.
    pub deep: f64,
    /// Of the flight against the round, radians.
    pub rises: f64,
    /// Thickness of a flight, square to it, mm.
    pub flight: f64,
    /// Of the zone, along the axis, mm.
    pub long: f64,
    /// 1/s.
    pub turns: f64,
    /// MPa·s.
    pub viscosity: f64,
}

impl Screw {
    pub fn check(&self) -> Result<(), DieError> {
        positive(self.barrel, "the bore of the barrel")?;
        positive(self.deep, "the depth of the channel")?;
        positive(self.long, "the length of the zone")?;
        positive(self.turns, "the speed of the screw")?;
        positive(self.viscosity, "the viscosity")?;
        if !(self.rises > 0.0 && self.rises < 0.5 * PI) {
            return Err(DieError::Value("the angle of the flight"));
        }
        if !(self.flight >= 0.0) || self.deep >= 0.5 * self.barrel {
            return Err(DieError::Value("the flight or the depth of the channel"));
        }
        positive(self.wide(), "a flight as thick as its channel is wide").map(|_| ())
    }

    /// Of the channel, square to the flight, mm.
    pub fn wide(&self) -> f64 {
        PI * self.barrel * self.rises.sin() - self.flight
    }

    /// mm/s, of the barrel past the screw.
    pub fn speed(&self) -> f64 {
        PI * self.barrel * self.turns
    }

    /// The rate the drag alone shears the melt at, 1/s.
    pub fn rate(&self) -> f64 {
        self.speed() / self.deep
    }

    /// mm³/s, dragged forward.
    pub fn forward(&self) -> f64 {
        0.5 * self.wide() * self.deep * self.speed() * self.rises.cos()
    }

    /// mm³/s pushed back by each MPa.
    pub fn back(&self) -> f64 {
        self.wide() * self.deep.powi(3) * self.rises.sin() / (12.0 * self.viscosity * self.long)
    }

    /// MPa, with nothing let out.
    pub fn most(&self) -> f64 {
        self.forward() / self.back()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_metering_zone_carries_what_the_formula_says() {
        let own = Screw {
            barrel: 60.0,
            deep: 3.0,
            rises: 17.65_f64.to_radians(),
            flight: 6.0,
            long: 600.0,
            turns: 1.0,
            viscosity: 0.001,
        };
        own.check().unwrap();
        assert!((own.wide() - 51.152_154).abs() < 1e-6);
        assert!((own.forward() - 13_782.109).abs() < 1e-3);
        assert!((own.back() - 58.160_304).abs() < 1e-6);
        assert!((own.most() - 236.967_624).abs() < 1e-6);
        let thick = Screw {
            flight: 60.0,
            ..own
        };
        assert!(thick.check().is_err());
    }
}
