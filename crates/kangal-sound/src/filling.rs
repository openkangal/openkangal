// SPDX-License-Identifier: AGPL-3.0-or-later
//! A gas that cannot swing freely, because walls or fibres are everywhere near:
//! it behaves as a gas of another density and stiffness, both complex and
//! changing with the frequency. Lengths in m. Design: `docs/design/sound.md`,
//! "Narrow passages" and "Wool and foam".

use crate::gas::{Gas, Section};
use crate::SoundError;
use kangal_linsolve::c64;
use std::f64::consts::TAU;

/// Wool or open foam whose skeleton stands still, by its five numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wool {
    /// Against a steady flow, Pa s/m².
    pub resistivity: f64,
    /// The part of the volume that is gas.
    pub open: f64,
    /// How much longer the ways through it are, squared; 1 or more.
    pub winding: f64,
    /// The lengths that count for rubbing and for warmth, m.
    pub rubbing: f64,
    pub warming: f64,
}

/// What the gas swings in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Inside {
    Passage(Section),
    Wool(Wool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filling {
    pub gas: Gas,
    pub inside: Inside,
}

impl Filling {
    pub(crate) fn check(&self) -> Result<(), SoundError> {
        let bad = |what: &str| Err(SoundError::BadValue(what.into()));
        if !self.gas.is_usable() {
            return bad("the gas in a narrow space");
        }
        match self.inside {
            Inside::Passage(s) if !s.is_usable() => bad("the width of a narrow passage"),
            Inside::Wool(w) => {
                let sizes = [w.resistivity, w.rubbing, w.warming];
                let good = sizes.iter().all(|v| *v > 0.0 && v.is_finite());
                match good && w.open > 0.0 && w.open <= 1.0 && w.winding >= 1.0 {
                    true => Ok(()),
                    false => bad("one of the five numbers of a wool"),
                }
            }
            Inside::Passage(_) => Ok(()),
        }
    }

    /// The density over that of the free gas, and the stiffness against being
    /// pressed together over `rho c²`.
    pub fn ratios(&self, frequency: f64) -> [c64; 2] {
        let g = &self.gas;
        let one = c64::new(1.0, 0.0);
        let turns = g.turns(frequency);
        match self.inside {
            Inside::Passage(section) => {
                let warmth = section.mean(g.prandtl * turns);
                [
                    one / section.mean(turns),
                    one / (g.kappa - warmth * (g.kappa - 1.0)),
                ]
            }
            Inside::Wool(w) => {
                let against = w.resistivity * w.open;
                let x = TAU * frequency * g.density * w.winding / against;
                let y = turns * g.prandtl * w.warming * w.warming / 8.0;
                let by = x * 4.0 * g.viscosity * w.winding / (against * w.rubbing * w.rubbing);
                let drag = c64::new(1.0, by).sqrt() / c64::new(0.0, x);
                let warm = one + c64::new(1.0, 0.5 * y).sqrt() / c64::new(0.0, y);
                [
                    (one + drag) * (w.winding / w.open),
                    one / ((g.kappa - (g.kappa - 1.0) / warm) * w.open),
                ]
            }
        }
    }

    /// The wave number, 1/m, and the impedance over that of the free gas.
    pub fn wave(&self, frequency: f64) -> (c64, c64) {
        let [density, stiffness] = self.ratios(frequency);
        let free = TAU * frequency / self.gas.speed;
        (
            (density / stiffness).sqrt() * free,
            (density * stiffness).sqrt(),
        )
    }

    /// How fast a wave runs through it, m/s, and what it loses, dB/m.
    pub fn runs(&self, frequency: f64) -> (f64, f64) {
        let (k, _) = self.wave(frequency);
        let to_db = 20.0 / std::f64::consts::LN_10;
        (TAU * frequency / k.re, -k.im * to_db)
    }

    /// `rho c / Z` of a layer of this `depth` (m) before a hard wall.
    pub fn before_wall(&self, frequency: f64, depth: f64) -> c64 {
        let (k, impedance) = self.wave(frequency);
        let inside = k * depth;
        // Nothing comes back through a layer this thick.
        let turn = if inside.im < -20.0 {
            c64::new(0.0, -1.0)
        } else {
            inside.tan()
        };
        c64::new(0.0, 1.0) * turn / impedance
    }
}

/// A thin sheet with many small round holes, some air behind it and a hard wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Perforated {
    pub gas: Gas,
    /// Diameter of a hole, thickness of the sheet, m.
    pub hole: f64,
    pub sheet: f64,
    /// The part of the sheet that is open.
    pub open: f64,
    /// Of the air behind, m.
    pub depth: f64,
    /// How often the rubbing on the faces of the sheet counts: 1 to 4.
    pub ends: f64,
}

impl Perforated {
    pub(crate) fn check(&self) -> Result<(), SoundError> {
        let sizes = [self.hole, self.sheet, self.depth];
        let good = sizes.iter().all(|v| *v > 0.0 && v.is_finite())
            && self.open > 0.0
            && self.open < 1.0
            && self.ends >= 0.0
            && self.ends.is_finite();
        match good && self.gas.is_usable() {
            true => Ok(()),
            false => Err(SoundError::BadValue("a perforated sheet".into())),
        }
    }

    /// The impedance of the sheet alone over that of the gas.
    pub fn sheet(&self, frequency: f64) -> c64 {
        let g = &self.gas;
        let hole = Section::Round {
            radius: 0.5 * self.hole,
        };
        let long = c64::new(self.sheet, 0.0) / hole.mean(g.turns(frequency)) + 0.85 * self.hole;
        let moved = c64::new(0.0, TAU * frequency * g.density) * long;
        (moved + self.ends * g.rubbing(frequency)) / (self.open * g.impedance())
    }

    pub(crate) fn admittance(&self, frequency: f64) -> c64 {
        let turn = (TAU * frequency / self.gas.speed * self.depth).tan();
        // The air behind has -j / tan; nothing divides by zero this way.
        c64::new(turn, 0.0) / (self.sheet(frequency) * turn - c64::new(0.0, 1.0))
    }

    /// Smaller waves than ten holes see the holes one by one.
    pub(crate) fn is_known(&self, frequency: f64) -> bool {
        self.gas.speed / frequency > 10.0 * self.hole.max(self.sheet)
    }
}

#[cfg(test)]
#[path = "filling_tests.rs"]
mod tests;
