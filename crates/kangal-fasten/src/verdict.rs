// SPDX-License-Identifier: AGPL-3.0-or-later
//! One demand of a rule and how far the joint uses it up.

/// A demand and what became of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    /// What is demanded, in words.
    pub what: &'static str,
    /// What acts and what is allowed, in the unit of the demand.
    pub acting: f64,
    pub allowed: f64,
    pub of: Measure,
}

/// What a demand compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// MPa.
    Stress,
    /// N.
    Force,
    /// Plain numbers.
    Share,
}

impl Verdict {
    /// A demand on stresses.
    pub fn new(what: &'static str, acting: f64, allowed: f64) -> Verdict {
        Verdict {
            what,
            acting,
            allowed,
            of: Measure::Stress,
        }
    }

    /// A demand on forces.
    pub fn force(what: &'static str, acting: f64, allowed: f64) -> Verdict {
        Verdict {
            of: Measure::Force,
            ..Verdict::new(what, acting, allowed)
        }
    }

    /// A demand on plain numbers.
    pub fn share(what: &'static str, acting: f64, allowed: f64) -> Verdict {
        Verdict {
            of: Measure::Share,
            ..Verdict::new(what, acting, allowed)
        }
    }

    /// The part of the allowed that acts; above 1 it does not hold. What is no
    /// number stays none, and [`worst`] puts it first.
    pub fn utilisation(&self) -> f64 {
        if self.acting <= 0.0 {
            0.0
        } else if self.allowed > 0.0 {
            // Without the sign a NaN may carry.
            (self.acting / self.allowed).abs()
        } else {
            f64::INFINITY
        }
    }

    pub fn holds(&self) -> bool {
        self.utilisation() <= 1.0
    }
}

/// The demand that is used up most.
pub fn worst(all: &[Verdict]) -> Option<&Verdict> {
    all.iter()
        .max_by(|a, b| a.utilisation().total_cmp(&b.utilisation()))
}
