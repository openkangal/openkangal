// SPDX-License-Identifier: AGPL-3.0-or-later
//! What faces that press on each other lose by rubbing, and a fluid that comes
//! between them. Design: `docs/design/nonlinear.md`, "Wear" and "A fluid that
//! enters a joint".

use std::collections::BTreeSet;

/// Depth worn off over pressure and way rubbed (Archard).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wear {
    /// Of the first and the second face, mm²/N: 1e-9 of the number in mm³/(N m)
    /// times 1e6, so 1e-5 mm³/(N m) is 1e-8.
    pub numbers: [f64; 2],
    /// Every way rubbed counts so many times: the stages are one repeat of many.
    pub repeats: f64,
}

impl Wear {
    pub fn is_usable(&self) -> bool {
        let good = |v: &f64| *v >= 0.0 && v.is_finite();
        self.numbers.iter().all(good) && self.repeats > 0.0 && self.repeats.is_finite()
    }

    /// Of both faces together, with the repeats.
    pub(crate) fn whole(&self) -> f64 {
        self.repeats * (self.numbers[0] + self.numbers[1])
    }

    /// The part of the first and of the second face in what is worn off.
    pub(crate) fn shares(&self) -> [f64; 2] {
        let sum = self.numbers[0] + self.numbers[1];
        self.numbers.map(|k| if sum > 0.0 { k / sum } else { 0.0 })
    }
}

/// A pressure that stands at the edge of a joint and goes in where the faces press
/// less than it.
#[derive(Clone, Debug, PartialEq)]
pub struct Fluid {
    /// It enters where the faces press with less than this times its pressure.
    pub factor: f64,
    pub sources: Vec<Source>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// MPa, with the factor of this load set.
    pub pressure: f64,
    pub set: usize,
    pub body: usize,
    /// The nodes of the body it stands on.
    pub nodes: BTreeSet<u32>,
}

impl Fluid {
    pub fn is_usable(&self) -> bool {
        let good = |v: f64| v > 0.0 && v.is_finite();
        good(self.factor)
            && !self.sources.is_empty()
            && self.sources.iter().all(|s| good(s.pressure))
    }
}
