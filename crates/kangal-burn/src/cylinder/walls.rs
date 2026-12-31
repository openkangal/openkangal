// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat to the walls of a cylinder: the law of the mean speed of the gas, G. Woschni 1967, with
//! 129.8 for a pressure in bar and the temperature to the power -0.55. It was fitted to one kind
//! of engine and is usually fitted anew.

use super::crank::Crank;
use crate::BurnError;

/// Of the mean speed of the piston: while the gas is changed, and with the valves shut.
const CHANGED: f64 = 6.18;
const SHUT: f64 = 2.28;
/// Of what the fire adds, m/(s K).
const FIRE: f64 = 3.24e-3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walls {
    /// K
    pub head: f64,
    pub piston: f64,
    pub sleeve: f64,
    /// Times the law, to meet a measured pressure.
    pub times: f64,
    /// What the pressure would be without fire: `p V^n` stays. Usually [`Walls::SHUT_IN`].
    pub shut_in: f64,
}

/// The gas when the intake closes: what the fire adds counts from it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Closed {
    pub pressure: f64,
    pub temperature: f64,
    pub volume: f64,
}

/// The law itself, W/(m² K): Pa, K, m/s and m.
pub(super) fn film(pressure: f64, t: f64, speed: f64, bore: f64) -> f64 {
    let bar = 1e-5 * pressure;
    129.8 * bar.powf(0.8) * speed.powf(0.8) * bore.powf(-0.2) * t.powf(-0.55)
}

/// What the gas is doing.
#[derive(Clone, Copy, Debug)]
pub(super) enum Doing<'a> {
    /// The valves are shut; is there fire yet?
    Shut(&'a Closed, bool),
    Changed,
}

impl Walls {
    pub const SHUT_IN: f64 = 1.32;

    pub fn check(&self) -> Result<(), BurnError> {
        let warm = [self.head, self.piston, self.sleeve];
        let good = warm.iter().all(|t| (200.0..2000.0).contains(t));
        match good && self.times >= 0.0 && (self.times + self.shut_in).is_finite() {
            true => Ok(()),
            false => Err(BurnError::BadInput("the temperatures of the walls")),
        }
    }

    /// W/(m² K) at the pressure and the mean temperature of all gas.
    pub(super) fn film(
        &self,
        crank: &Crank,
        turns: f64,
        [pressure, mean, volume]: [f64; 3],
        doing: Doing,
    ) -> f64 {
        let piston = crank.stroke * turns / std::f64::consts::PI;
        let speed = match doing {
            Doing::Changed => CHANGED * piston,
            Doing::Shut(_, false) => SHUT * piston,
            Doing::Shut(c, true) => {
                let without = c.pressure * (c.volume / volume).powf(self.shut_in);
                let of = crank.swept() * c.temperature / (c.pressure * c.volume);
                SHUT * piston + FIRE * of * kangal_field::larger(pressure - without, 0.0)
            }
        };
        self.times * film(pressure, mean, speed, crank.bore)
    }

    /// W for each W/(m² K) from gas of `t` that touches all walls.
    pub(super) fn takes(&self, crank: &Crank, volume: f64, t: f64) -> f64 {
        crank.piston() * (2.0 * t - self.head - self.piston)
            + crank.sleeve(volume) * (t - self.sleeve)
    }
}
