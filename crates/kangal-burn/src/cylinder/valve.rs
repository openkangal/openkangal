// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gas through a valve: that of a nozzle without loss, times the area that counts.

use crate::BurnError;
use std::f64::consts::PI;

/// So near to one pressure on both sides the flow goes straight with their difference.
const EVEN: f64 = 1e-4;

/// Angles in rad from the top at which it burns, both later than it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Valve {
    /// Of the seat, m.
    pub across: f64,
    /// The largest lift, m.
    pub lift: f64,
    pub opens: f64,
    pub closes: f64,
    /// The area that counts over the area of the gap.
    pub counts: f64,
}

impl Valve {
    pub fn check(&self) -> Result<(), BurnError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        let sizes = good(self.across) && good(self.lift);
        let counts = self.counts > 0.0 && self.counts <= 1.0;
        match sizes && counts && self.opens > 0.0 && self.closes > self.opens {
            true => Ok(()),
            false => Err(BurnError::BadInput("the size or the angles of a valve")),
        }
    }

    /// m² that count. It lifts and falls as the square of a sine; behind the gap the throat is
    /// not wider than the seat.
    pub fn area(&self, angle: f64) -> f64 {
        if !(self.opens..self.closes).contains(&angle) {
            return 0.0;
        }
        let part = (angle - self.opens) / (self.closes - self.opens);
        let lift = self.lift * (PI * part).sin().powi(2);
        self.counts * (PI * self.across * lift).min(0.25 * PI * self.across.powi(2))
    }
}

/// kg/s through `area` from gas of `from` (Pa, K, J/(kg K), its two heat capacities over each
/// other) to the pressure `to`, which is not above it.
pub fn pours(area: f64, [pressure, t, r, heats]: [f64; 4], to: f64) -> f64 {
    let g = heats;
    let of = |z: f64| {
        let z = z.max((2.0 / (g + 1.0)).powf(g / (g - 1.0)));
        z.powf(1.0 / g) * (2.0 * g / (g - 1.0) * (1.0 - z.powf((g - 1.0) / g))).sqrt()
    };
    let z = to / pressure;
    let part = match 1.0 - z < EVEN {
        true => of(1.0 - EVEN) * (1.0 - z).max(0.0) / EVEN,
        false => of(z),
    };
    area * pressure / (r * t).sqrt() * part
}

/// How fast a pressure evens out through `area` where the flow goes straight with the
/// difference, 1/s: steps have to be shorter than that.
pub(super) fn evens(area: f64, [t, r, heats]: [f64; 3], volume: f64) -> f64 {
    heats * area * (r * t).sqrt() * (2.0 / EVEN).sqrt() / volume
}
