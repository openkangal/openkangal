// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the current on a shield brings to the wire inside. A tube by its wall (S. A.
//! Schelkunoff 1934, held against the exact form with Bessel functions); of a braid what
//! gets through its holes has to be known from a measurement.

use crate::vector::J;
use crate::{c64, WaveError, LIGHT, Z0};
use std::f64::consts::{PI, TAU};

/// A wall thicker than this part of the radius is off by more than half a percent.
const THIN: f64 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shield {
    Tube {
        /// Its inside radius and its wall, mm.
        inner: f64,
        wall: f64,
        /// ohm mm.
        resistivity: f64,
    },
    Braid {
        /// Against a steady current, ohm/mm.
        resistance: f64,
        /// Diameter of its wires, mm.
        wire: f64,
        /// Of them, ohm mm.
        resistivity: f64,
        /// H/mm: measured.
        holes: f64,
    },
}

/// The resistors that close the wire inside, ohm; the voltage is that on `here`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShieldedEnds {
    pub here: f64,
    pub there: f64,
}

/// `x / sinh x` for `x` with a real part of 0 or more.
fn over_sinh(x: c64) -> c64 {
    if x.norm() < 1e-4 {
        return c64::new(1.0, 0.0) - x * x / 6.0;
    }
    let fades = (-x).exp();
    x * fades * 2.0 / (c64::new(1.0, 0.0) - fades * fades)
}

impl Shield {
    fn check(&self) -> Result<(), WaveError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        let bad = |what: &str| Err(WaveError::BadValue(what.into()));
        match *self {
            Shield::Tube {
                inner,
                wall,
                resistivity,
            } => match good(inner) && good(wall) && good(resistivity) {
                false => bad("a size or the resistivity of the tube"),
                true if wall > THIN * inner => {
                    bad("a wall thicker than a fifth of the radius of the tube")
                }
                true => Ok(()),
            },
            Shield::Braid {
                resistance,
                wire,
                resistivity,
                holes,
            } => {
                let known = holes >= 0.0 && holes.is_finite();
                match good(resistance) && good(wire) && good(resistivity) && known {
                    true => Ok(()),
                    false => bad("a value of the braid"),
                }
            }
        }
    }

    /// The voltage along the wire inside for each A on the shield, ohm/mm.
    pub fn transfer(&self, frequency: f64) -> Result<c64, WaveError> {
        self.check()?;
        if !(frequency >= 0.0 && frequency.is_finite()) {
            return Err(WaveError::BadValue("the frequency".into()));
        }
        let through = |thick: f64, resistivity: f64| {
            // One over the depth of the skin.
            let k = (PI * frequency * Z0 / LIGHT / resistivity).sqrt();
            over_sinh(c64::new(k * thick, k * thick))
        };
        Ok(match *self {
            Shield::Tube {
                inner,
                wall,
                resistivity,
            } => {
                let steady = resistivity / (TAU * (inner + 0.5 * wall) * wall);
                through(wall, resistivity) * steady
            }
            Shield::Braid {
                resistance,
                wire,
                resistivity,
                holes,
            } => through(wire, resistivity) * resistance + J * (TAU * frequency * holes),
        })
    }

    /// The voltage at one end of a cable short against a wave, V for each A on its shield.
    pub fn brings(
        &self,
        frequency: f64,
        length: f64,
        ends: ShieldedEnds,
    ) -> Result<c64, WaveError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        if !(good(ends.here) && good(ends.there) && good(length)) {
            return Err(WaveError::BadValue("the length or a resistance".into()));
        }
        let share = ends.here / (ends.here + ends.there);
        Ok(self.transfer(frequency)? * (length * share))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Copper, 1.5 mm inside, a wall of 0.1 mm: exact values with Bessel functions, ohm/m.
    #[test]
    fn a_tube_lets_in_what_the_exact_form_says() {
        let tube = Shield::Tube {
            inner: 1.5,
            wall: 0.1,
            resistivity: 1e3 / 5.8e7,
        };
        for (f, wanted) in [(1e3, 0.017_703_6), (1e6, 0.015_919), (1e7, 0.002_002_02)] {
            let found = 1e3 * tube.transfer(f).unwrap().norm();
            assert!((found / wanted - 1.0).abs() < 1e-3, "{f}: {found}");
        }
        let ends = ShieldedEnds {
            here: 50.0,
            there: 150.0,
        };
        let own = tube.brings(1e3, 1000.0, ends).unwrap().norm();
        assert!((own / (0.25 * 0.017_703_6) - 1.0).abs() < 1e-3);
        // Far up nothing is left, and nothing is no number.
        assert!(tube.transfer(1e12).unwrap().norm() < 1e-30);
    }

    #[test]
    fn a_braid_has_its_holes() {
        let braid = |holes: f64| Shield::Braid {
            resistance: 1e-5,
            wire: 0.1,
            resistivity: 1.7e-5,
            holes,
        };
        let steady = braid(1e-12).transfer(0.0).unwrap();
        assert!((steady.norm() - 1e-5).abs() < 1e-18);
        // High up only the holes count.
        let high = braid(1e-12).transfer(1e9).unwrap();
        assert!((high.norm() / (TAU * 1e9 * 1e-12) - 1.0).abs() < 1e-6);
        assert!(braid(-1.0).transfer(1e6).is_err());
        let thick = Shield::Tube {
            inner: 1.0,
            wall: 0.5,
            resistivity: 1.7e-5,
        };
        assert!(thick.transfer(1e6).is_err());
    }
}
