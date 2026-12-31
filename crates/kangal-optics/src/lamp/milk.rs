// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that let light in and throw it about inside: opal glass, milky
//! plastics. The angles are those of L. Henyey and J. Greenstein (1941).

use super::source::leaning;
use crate::random::Random;
use glam::DVec3;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Milk {
    /// The mean way between two throws, mm.
    pub free: f64,
    /// The mean cosine of the angle of a throw: 1 straight on, 0 to all sides
    /// alike.
    pub forward: f64,
}

impl Milk {
    pub(super) fn is_sound(&self) -> bool {
        self.free > 0.0 && self.free.is_finite() && self.forward.abs() < 1.0
    }

    /// The way to the next throw, mm.
    pub(super) fn way(&self, chance: &mut Random) -> f64 {
        -self.free * (1.0 - chance.part()).ln()
    }

    fn cos(&self, part: f64) -> f64 {
        let g = self.forward;
        if g.abs() < 1e-3 {
            return 1.0 - 2.0 * part;
        }
        let q = (1.0 - g * g) / (1.0 - g + 2.0 * g * part);
        ((1.0 + g * g - q * q) / (2.0 * g)).clamp(-1.0, 1.0)
    }

    pub(super) fn thrown(&self, along: DVec3, chance: &mut Random) -> DVec3 {
        let cos = self.cos(chance.part());
        leaning(along, cos, TAU * chance.part())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mean cosine is the forward share, and the part thrown back is
    /// `(1 - g^2)/(2 g) (1/sqrt(1 + g^2) - 1/(1 + g))`.
    #[test]
    fn throws_go_forward() {
        let m = Milk {
            free: 2.0,
            forward: 0.8,
        };
        let n = 100_000;
        let all = (0..n).map(|i| m.cos((f64::from(i) + 0.5) / f64::from(n)));
        let (mut sum, mut back) = (0.0, 0.0);
        for c in all {
            sum += c;
            back += f64::from(u8::from(c < 0.0));
        }
        assert!((sum / f64::from(n) - 0.8).abs() < 1e-5);
        assert!((back / f64::from(n) - 0.050695).abs() < 2e-5);
        let mut chance = Random::new(2);
        let way: f64 = (0..n).map(|_| m.way(&mut chance)).sum::<f64>() / f64::from(n);
        assert!((way - 2.0).abs() < 0.03, "{way}");
    }
}
