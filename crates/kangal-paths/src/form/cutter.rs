// SPDX-License-Identifier: AGPL-3.0-or-later
//! The end of a cutter: a flat disc whose rim is rounded.

/// `flat` 0: a ball; `round` 0: a flat cutter. mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cutter {
    /// Radius of the flat part of its end.
    pub flat: f64,
    /// Radius of its rim.
    pub round: f64,
}

impl Cutter {
    /// Of a diameter and the radius of its corners, no more than half of it.
    pub fn new(diameter: f64, corner: f64) -> Cutter {
        let round = corner.clamp(0.0, 0.5 * diameter);
        Cutter {
            flat: 0.5 * diameter - round,
            round,
        }
    }

    pub fn ball(radius: f64) -> Cutter {
        Cutter {
            flat: 0.0,
            round: radius,
        }
    }

    pub fn radius(&self) -> f64 {
        self.flat + self.round
    }

    /// Larger by `by` on all sides: its rim, not its flat.
    pub fn grown(&self, by: f64) -> Cutter {
        Cutter {
            round: self.round + by,
            ..*self
        }
    }

    /// How much higher than its tip its end is, `far` from its axis.
    pub fn rise(&self, far: f64) -> f64 {
        let out = (far - self.flat).max(0.0);
        self.round - (self.round * self.round - out * out).max(0.0).sqrt()
    }

    /// How steep its end is there.
    pub(super) fn slope(&self, far: f64) -> f64 {
        let out = far - self.flat;
        match out > 0.0 {
            true => out / (self.round * self.round - out * out).max(1e-300).sqrt(),
            false => 0.0,
        }
    }
}
