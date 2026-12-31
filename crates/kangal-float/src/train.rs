// SPDX-License-Identifier: AGPL-3.0-or-later
//! The water under even low waves, and what it does to a short stretch of a slender round bar
//! that lies in it any way (Morison, by the part of the motion across the bar). SI units.

use crate::sea::wave_number;
use glam::DVec3;
use std::f64::consts::{PI, TAU};

/// Even waves over a level ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Train {
    pub deep: f64,
    /// From the trough to the crest.
    pub height: f64,
    pub period: f64,
    pub g: f64,
}

/// The water at one place, along the wave and upwards.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moving {
    pub speed: [f64; 2],
    /// How fast that changes.
    pub change: [f64; 2],
}

/// What stands for the bar in the law.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Law {
    /// Of the water, kg/m³.
    pub density: f64,
    pub drag: f64,
    pub inertia: f64,
}

impl Train {
    pub fn wave_number(&self) -> f64 {
        wave_number(TAU / self.period, self.deep, self.g)
    }

    /// Does so high a wave break? By the depth, or by its own length.
    pub fn breaks(&self) -> bool {
        let long = TAU / self.wave_number();
        self.height > 0.78 * self.deep || self.height > 0.14 * long
    }

    /// The water `up` above the level (below 0), where the wave has yet to go `turn` (rad)
    /// until its crest is there. `k`: its [`Train::wave_number`]. At rest above the level and
    /// in the ground.
    pub fn at(&self, k: f64, up: f64, turn: f64) -> Moving {
        if !(up <= 0.0 && up >= -self.deep) {
            return Moving::default();
        }
        // `cosh k(z + d) / sinh kd` and the same with sinh, in numbers that stay small.
        let (down, back) = ((k * up).exp(), (-k * (up + 2.0 * self.deep)).exp());
        let whole = 1.0 - (-2.0 * k * self.deep).exp();
        let (level, upright) = ((down + back) / whole, (down - back) / whole);
        let omega = TAU / self.period;
        let speed = 0.5 * self.height * omega;
        Moving {
            speed: [speed * level * turn.cos(), speed * upright * turn.sin()],
            change: [
                omega * speed * level * turn.sin(),
                -omega * speed * upright * turn.cos(),
            ],
        }
    }
}

impl Law {
    /// The push on a metre of a bar along `axis`, N/m, in water that goes with `speed`.
    pub fn push(&self, diameter: f64, axis: DVec3, speed: DVec3, change: DVec3) -> DVec3 {
        let across = |v: DVec3| v - axis * v.dot(axis);
        let (v, a) = (across(speed), across(change));
        let round = 0.25 * PI * diameter * diameter;
        v * (0.5 * self.density * self.drag * diameter * v.length())
            + a * (self.density * self.inertia * round)
    }
}
