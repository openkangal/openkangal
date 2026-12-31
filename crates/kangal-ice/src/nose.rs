// SPDX-License-Identifier: AGPL-3.0-or-later
//! The front line of a round nose, without a computed flow: what strikes it and the exchange of
//! heat there (I. Langmuir, K. B. Blodgett 1946, as D. N. Anderson, NASA/CR-2004-212875, 3.8 to
//! 3.13 and 3.31, gives them).

use crate::{Air, DROP};

/// The least number of inertia at which a drop strikes: before the nose of a rod it obeys
/// `K x'' + x' + 2 x = 0` and swings through the wall only for `8 K > 1`.
const LEAST: f64 = 0.125;

/// A round nose across a stream: a rod, or the front of a wing.
///
/// What strikes it is told of a rod of this diameter: the numbers of inertia of Langmuir and
/// Blodgett are by its radius. For the nose of a wing the source puts twice the radius of the nose
/// where a rod has its radius, so a wing catches like a rod twice as thick as its nose. The
/// exchange of heat is that of a rod as thick as the nose, for both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nose {
    /// Twice its radius, m.
    pub diameter: f64,
    /// Of the stream, m/s.
    pub speed: f64,
}

impl Nose {
    /// How hard drops of `size` m are to turn before a rod, `ρ d² v / (18 μ r)`, `r` the radius of
    /// the rod; none strikes at 1/8 or less.
    pub fn inertia(&self, size: f64, air: &Air) -> f64 {
        DROP * size * size * self.speed / (9.0 * air.viscosity * self.diameter)
    }

    /// The same as if their drag were that of slow drops. Good from 14 to 600 by the number of
    /// Reynolds of the drops.
    pub fn slowed(&self, size: f64, air: &Air) -> f64 {
        let k = self.inertia(size, air);
        let re = air.density * self.speed * size / air.viscosity;
        LEAST + (k - LEAST) / (0.8388 + 0.001_483 * re + 0.1847 * re.sqrt())
    }

    /// What strikes the front line over what would without the body.
    pub fn catches(&self, size: f64, air: &Air) -> f64 {
        let over = self.slowed(size, air) - LEAST;
        if over <= 0.0 {
            return 0.0;
        }
        let a = 1.40 * over.powf(0.84);
        a / (1.0 + a)
    }

    /// The exchange of heat at the front line, W/(m² K).
    pub fn film(&self, air: &Air) -> f64 {
        let re = self.speed * self.diameter * air.density / air.viscosity;
        air.conductivity / self.diameter * 1.14 * air.prandtl().powf(0.4) * re.sqrt()
    }
}
