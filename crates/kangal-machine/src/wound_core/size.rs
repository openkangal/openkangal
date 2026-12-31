// SPDX-License-Identifier: AGPL-3.0-or-later
//! A core of two halves with three legs: its measures and what follows from
//! them. The outer legs and the yokes are half as wide as the middle leg, so
//! that the flux density is the same all around.

use super::{CLEAR, CORNER};
use kangal_electro::MU_0;
use std::f64::consts::PI;

/// mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    /// The middle leg, across its two windows and along them.
    pub leg: f64,
    pub deep: f64,
    /// Each window: along the leg and away from it.
    pub high: f64,
    pub wide: f64,
}

/// The middle legs of our own row, square ones, mm.
const ROW: [f64; 14] = [
    4.0, 5.0, 6.0, 7.0, 8.0, 10.0, 12.0, 14.0, 17.0, 20.0, 25.0, 30.0, 40.0, 50.0,
];
/// Of a window over the leg: proportions of ours, near those with the least
/// heat for their size.
const HIGH: f64 = 2.2;
const WIDE: f64 = 0.8;

/// W/(mm² K⁴) and W/(mm² K^1.25), of lacquer in still air at the level of
/// the sea (W. T. McLyman, JPL TM 33-767, 1976, appendix C).
const RADIATED: f64 = 5.670e-14 * 0.95;
const CARRIED: f64 = 2.17e-6;
const ZERO_CELSIUS: f64 = 273.15;

/// W/mm² that leave a face so many K warmer than the air.
fn leaves(around: f64, warmer: f64) -> f64 {
    let cold = around + ZERO_CELSIUS;
    RADIATED * ((cold + warmer).powi(4) - cold.powi(4)) + CARRIED * warmer.powf(1.25)
}

impl Size {
    pub(super) fn is_usable(&self) -> bool {
        let all = [self.leg, self.deep, self.high, self.wide];
        all.into_iter().all(|v| v > 0.0 && v.is_finite()) && self.coil_height() > 0.0
    }

    /// Our own row, the smallest first.
    pub fn row() -> impl Iterator<Item = Size> {
        ROW.into_iter().map(|leg| Size {
            leg,
            deep: leg,
            high: HIGH * leg,
            wide: WIDE * leg,
        })
    }

    /// mm² of the middle leg.
    pub fn section(&self) -> f64 {
        self.leg * self.deep
    }

    /// mm² of one window.
    pub fn window(&self) -> f64 {
        self.high * self.wide
    }

    /// mm of a mean turn.
    pub fn turn(&self) -> f64 {
        2.0 * (self.leg + self.deep) + PI * self.wide
    }

    /// mm the flux goes around: both legs, both yokes and four corners.
    pub fn way(&self) -> f64 {
        2.0 * (self.high + self.wide) + 4.0 * CORNER * self.leg
    }

    /// mm³ of the core.
    pub fn volume(&self) -> f64 {
        self.section() * self.way()
    }

    /// `Ae² Wa / lt`, mm⁵.
    pub fn number(&self) -> f64 {
        self.section().powi(2) * self.window() / self.turn()
    }

    /// mm of a coil along the leg.
    pub fn coil_height(&self) -> f64 {
        self.high - 2.0 * CLEAR * self.wide
    }

    /// mm² of core and coils that see the air.
    pub fn skin(&self) -> f64 {
        let (x, z) = (2.0 * (self.leg + self.wide), self.high + self.leg);
        let core = 2.0 * (x * z + z * self.deep + x * self.deep);
        // The coils stand out of the windows on both sides.
        let sides = 2.0 * self.wide * self.high;
        let ends = 2.0 * self.wide * (self.leg + 2.0 * self.wide);
        core + 2.0 * (sides + ends)
    }

    /// W that make it so many K warmer than the air.
    pub fn heat_at(&self, around: f64, warmer: f64) -> f64 {
        self.skin() * leaves(around, warmer)
    }

    /// K over the air with so many W; `None`: more than 1000 K.
    pub fn warmth(&self, around: f64, heat: f64) -> Option<f64> {
        warmth(around, heat / self.skin())
    }

    /// H, for one turn, of a gap in the middle leg with the field that bulges
    /// out of it on its four sides: each of the two directions by the way it widens
    /// between two legs in the plane, both multiplied, which is a rule.
    pub fn over_gap(&self, gap: f64) -> f64 {
        over_gap([self.leg, self.deep], gap, 0.5 * (self.high - gap))
    }
}

/// `leg`: from a yoke to the gap.
pub(super) fn over_gap(section: [f64; 2], gap: f64, leg: f64) -> f64 {
    let more = 2.0 / PI * (1.0 + (PI * leg / (2.0 * gap)).ln());
    let [a, b] = section.map(|x| x / gap + more);
    MU_0 * gap * a * b
}

/// K a face gets warmer than the air when it gives off `heat` W/mm².
pub(super) fn warmth(around: f64, heat: f64) -> Option<f64> {
    let (mut low, mut high) = (0.0, 1000.0);
    if !(leaves(around, high) > heat) {
        return None;
    }
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        match leaves(around, middle) > heat {
            true => high = middle,
            false => low = middle,
        }
    }
    Some(0.5 * (low + high))
}
