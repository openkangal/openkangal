// SPDX-License-Identifier: AGPL-3.0-or-later
//! The noise that air makes in a straight pipe or duct: the rule of VDI 2081
//! part 1. Design: `docs/design/flow-noise.md`, "Pipes".

use super::{positive, Noise, OCTAVES};
use crate::SoundError;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pipe {
    /// m².
    pub section: f64,
    /// m/s.
    pub velocity: f64,
}

impl Pipe {
    fn whole(&self) -> f64 {
        7.0 + 50.0 * self.velocity.log10() + 10.0 * self.section.log10()
    }

    /// Another published rule, that of the Woods guide to fans.
    fn other(&self) -> f64 {
        38.0 - 45.0 + 55.0 * self.velocity.log10() + 10.0 * self.section.log10()
    }

    pub fn noise(&self) -> Result<Noise, SoundError> {
        positive(&[
            ("the section of the pipe", self.section),
            ("the velocity in the pipe", self.velocity),
        ])?;
        let whole = self.whole();
        let shape = |f: f64| -2.0 - 26.0 * (1.14 + 0.02 * f / self.velocity).log10();
        let mut doubts = Vec::new();
        if !(3.0..=30.0).contains(&self.velocity) {
            doubts.push("the rule is made for the air of buildings, about 3 to 30 m/s".into());
        }
        Ok(Noise {
            bands: OCTAVES.map(|f| whole + shape(f)),
            tones: Vec::new(),
            // As far as the two rules are apart, but no less than 5 dB.
            uncertainty: (whole - self.other()).abs().max(5.0),
            doubts,
        })
    }
}
