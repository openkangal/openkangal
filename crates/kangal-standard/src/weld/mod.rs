// SPDX-License-Identifier: AGPL-3.0-or-later
//! The section of a weld and how a seam is broken up (docs/design/welds.md).
//! Two sizes are in use for a fillet: the leg `z` along the plates and the
//! throat `a`, the height of its triangle. Every place that shows one says
//! which.

mod groove;
mod pieces;
#[cfg(test)]
mod tests;

pub use groove::{Groove, Prepared};
pub use pieces::{row, Row};

/// The section of a fillet in a corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fillet {
    /// mm2, flat face.
    pub area: f64,
    /// The height from the root to the face, mm.
    pub throat: f64,
    /// The width of the face, mm.
    pub face: f64,
}

/// A fillet with the legs `z` in a corner of `angle` between the plates.
pub fn fillet(z: [f64; 2], angle: f64) -> Fillet {
    let twice = z[0] * z[1] * angle.sin();
    let face = (z[0] * z[0] + z[1] * z[1] - 2.0 * z[0] * z[1] * angle.cos()).sqrt();
    Fillet {
        area: 0.5 * twice,
        throat: twice / face,
        face,
    }
}

/// The equal legs of a fillet with the throat `a`.
pub fn leg_of(a: f64, angle: f64) -> f64 {
    a / (0.5 * angle).cos()
}

/// What a face raised by `h` adds to a fillet with a face `c` wide, mm2.
pub fn raised(c: f64, h: f64) -> f64 {
    if h <= 0.0 {
        return 0.0;
    }
    let r = (0.25 * c * c + h * h) / (2.0 * h);
    r * r * ((r - h) / r).acos() - (r - h) * (2.0 * r * h - h * h).sqrt()
}

/// The throat left when the plates stand `gap` apart: that much of one leg is
/// air, of the leg whose loss is worse. Zero: the weld is in the air.
pub fn throat_over(z: [f64; 2], angle: f64, gap: f64) -> f64 {
    let left = |z: [f64; 2]| match z[0] > 0.0 && z[1] > 0.0 {
        true => fillet(z, angle).throat,
        false => 0.0,
    };
    left([z[0] - gap, z[1]]).min(left([z[0], z[1] - gap]))
}

/// The throat to start from between plates of which the thinner one is `t`
/// thick: 0.7 of it, up to the next half millimetre, not under 3. A proposal,
/// no proof of strength.
pub fn usual_throat(t: f64) -> f64 {
    ((2.0 * 0.7 * t - 1e-9).ceil() / 2.0).max(3.0)
}

/// What a wire and a welder need for a mass of metal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Work {
    /// Parts of the wire that end up in the seam, 0 to 1.
    pub yield_of_wire: f64,
    /// kg in an hour of burning.
    pub rate: f64,
    /// The part of the time in which the arc burns, 0 to 1.
    pub share: f64,
}

impl Default for Work {
    fn default() -> Work {
        Work {
            yield_of_wire: 0.9,
            rate: 3.0,
            share: 0.3,
        }
    }
}

impl Work {
    pub fn is_usable(&self) -> bool {
        let part = |v: f64| v > 0.0 && v <= 1.0;
        part(self.yield_of_wire) && part(self.share) && self.rate.is_finite() && self.rate > 0.0
    }

    /// Of `mass` kg of metal: the wire, kg, and the time, minutes.
    pub fn of(&self, mass: f64) -> [f64; 2] {
        [
            mass / self.yield_of_wire,
            60.0 * mass / self.rate / self.share,
        ]
    }
}
