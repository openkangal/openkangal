// SPDX-License-Identifier: AGPL-3.0-or-later
//! How well the preload is known: the factor between the largest and the
//! least one a way of tightening gives.

use crate::error::{check, not_negative, positive, FastenError};

/// A way of tightening with its usual scatter. The factors lie in the ranges
/// VDI 2230 part 1 (2015), table A8 gives as a guide; compared with three
/// renderings of that table by others, not with the guideline itself. Where
/// more is at stake take the upper end with [`Tightening::Factor`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tightening {
    /// By turning until the bolt starts to yield: 1.2 to 1.4.
    Yield,
    /// By the length the bolt gains, measured: 1.1 to 1.5, with ultrasound
    /// up to 1.2.
    Length,
    /// With a torque wrench, the torque found by tests: 1.4 to 1.6.
    Torque,
    /// With a torque wrench, friction estimated: 1.6 to 2.0; up to 2.5 where
    /// little is known of it.
    TorqueEstimated,
    /// With an impact wrench: 2.5 to 4.
    Impact,
    /// Largest over least preload.
    Factor(f64),
}

impl Tightening {
    /// Largest over least preload.
    pub fn scatter(self) -> f64 {
        match self {
            Tightening::Yield => 1.3,
            Tightening::Length => 1.3,
            Tightening::Torque => 1.5,
            Tightening::TorqueEstimated => 1.8,
            Tightening::Impact => 3.0,
            Tightening::Factor(f) => f,
        }
    }
}

/// The preload of a bolt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preload {
    /// The middle one, as a computation takes it, N.
    pub middle: f64,
    pub tightening: Tightening,
    /// What is lost as the surfaces settle, N.
    pub settled: f64,
}

impl Preload {
    pub(super) fn checked(&self) -> Result<(), FastenError> {
        positive(self.middle, "the preload of a bolt")?;
        not_negative(self.settled, "the loss of preload")?;
        let scatter = self.tightening.scatter();
        check(
            scatter >= 1.0 && scatter.is_finite(),
            "a scatter of the preload of 1 or more",
        )
    }

    /// The largest preload after tightening.
    pub fn largest(&self) -> f64 {
        let s = self.tightening.scatter();
        2.0 * s / (1.0 + s) * self.middle
    }

    /// The least one, when the surfaces have settled.
    pub fn least(&self) -> f64 {
        2.0 / (1.0 + self.tightening.scatter()) * self.middle - self.settled
    }
}
