// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cell as an equivalent circuit: a source of the open voltage, a
//! resistance that answers at once, and some that answer after a while.

use crate::curve::{Curve, Map};
use crate::error::BatteryError;
use crate::HOUR;

/// A part of the voltage drop that comes and goes with a time of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Lag {
    /// ohm.
    pub resistance: Map,
    /// s.
    pub time: Map,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// What it is called in messages.
    pub name: String,
    /// Ah, from full to empty at its open voltage.
    pub capacity: f64,
    /// V over the charge.
    pub open: Curve,
    /// How the open voltage changes with the temperature, V/K, over the
    /// charge: it gives or takes heat that turns round with the current.
    pub entropy: Curve,
    /// ohm.
    pub series: Map,
    pub lags: Vec<Lag>,
    /// J/K.
    pub heat_capacity: f64,
    /// From the middle to the surface it is cooled at, K/W.
    pub inside: f64,
    /// The voltages it is held between, V.
    pub lowest: f64,
    pub highest: f64,
    /// The current it bears all the time, A; `None`: not known.
    pub most_current: Option<f64>,
    /// It must not get warmer, K.
    pub hottest: f64,
    /// The temperatures its numbers were measured at, K.
    pub measured: Option<[f64; 2]>,
}

/// How one cell of a pack differs from the others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unlike {
    /// Times the capacity, and times every resistance.
    pub capacity: f64,
    pub resistance: f64,
}

impl Unlike {
    pub const NOT: Unlike = Unlike {
        capacity: 1.0,
        resistance: 1.0,
    };
}

impl Cell {
    /// Can it be computed?
    pub fn check(&self) -> Result<(), BatteryError> {
        let above = |v: f64| v.is_finite() && v > 0.0;
        let not_below = |v: f64| v.is_finite() && v >= 0.0;
        let whole = [self.capacity, self.heat_capacity, self.lowest, self.hottest];
        let lags = self.lags.iter();
        let sound = whole.into_iter().all(above)
            && not_below(self.inside)
            && self.highest > self.lowest
            && self.most_current.is_none_or(above)
            && self.series.all(above)
            && { lags.clone() }.all(|l| l.resistance.all(not_below) && l.time.all(above));
        if !sound {
            return BatteryError::input(format!(
                "{}: capacity, heat capacity, voltages and resistances must be above zero, the \
                 upper voltage above the lower one",
                self.name
            ));
        }
        let falls = self.open.points().windows(2).any(|w| w[1][1] < w[0][1]);
        if falls || self.open.points().len() < 2 {
            return BatteryError::input(format!(
                "{}: its open voltage must be known at two charges at least and must not fall \
                 with rising charge",
                self.name
            ));
        }
        Ok(())
    }

    /// As of a full one, As.
    pub(crate) fn coulombs(&self) -> f64 {
        HOUR * self.capacity
    }

    /// All resistances together, as after a long time, ohm.
    pub fn resistance(&self, charge: f64, kelvin: f64) -> f64 {
        let lags = self.lags.iter().map(|l| l.resistance.at(charge, kelvin));
        self.series.at(charge, kelvin) + lags.sum::<f64>()
    }

    /// The energy between two charges at the open voltage, J.
    pub fn energy(&self, from: f64, to: f64) -> f64 {
        self.coulombs() * self.open.sum(from, to)
    }
}
