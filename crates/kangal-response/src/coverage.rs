// SPDX-License-Identifier: AGPL-3.0-or-later
//! Are there enough modes? What the modes take of an excitation held at
//! rest, and how far they reach beyond its frequencies.

use crate::{Drive, Excitation, Modes};

/// How well the modes stand for one excitation.
#[derive(Clone, Debug, PartialEq)]
pub struct Coverage {
    /// After each mode the part of the whole taken so far, 0 to 1: for a load
    /// of the work it does at rest, for a base of the mass that moves.
    pub taken: Vec<f64>,
    /// The highest natural frequency over the highest one of the load.
    pub reach: f64,
}

/// What a user should do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Enough,
    /// The load swings nearly as fast as the highest mode or faster.
    ReachTooShort,
    /// The modes take less than nine tenths, and nothing stands for the rest.
    TooLittleTaken,
}

/// The usual limits: modes up to one and a half times the highest frequency
/// of the load, and nine tenths of the whole.
pub(crate) const REACH: f64 = 1.5;
const TAKEN: f64 = 0.9;

impl Coverage {
    /// `whole` is the work of the loads at rest, `F K⁻¹ F` (twice the strain
    /// energy), or the mass that moves with the base; `highest` the highest
    /// frequency at which the load has something to say, Hz.
    pub fn of(modes: &Modes, excitation: &Excitation, whole: f64, highest: f64) -> Coverage {
        let mut sum = 0.0;
        let part = |(k, f): (usize, &f64)| {
            sum += match excitation.drive {
                // A free motion does not strain; `whole` leaves it out too.
                Drive::Force if modes.omega(k) == 0.0 => 0.0,
                Drive::Force => (f / modes.omega(k)).powi(2),
                Drive::Base(_) => f * f,
            };
            if whole > 0.0 {
                (sum / whole).min(1.0)
            } else {
                1.0
            }
        };
        Coverage {
            taken: excitation.forces.iter().enumerate().map(part).collect(),
            reach: modes.highest() / highest,
        }
    }

    /// How many modes take `part` of the whole; `None` when all together do
    /// not.
    pub fn needed(&self, part: f64) -> Option<usize> {
        self.taken.iter().position(|t| *t >= part).map(|k| k + 1)
    }

    /// The verdict by the usual limits. With the rest of the excitation in
    /// the sums only the reach counts.
    pub fn verdict(&self, with_rest: bool) -> Verdict {
        if self.reach < REACH {
            Verdict::ReachTooShort
        } else if with_rest || self.needed(TAKEN).is_some() {
            Verdict::Enough
        } else {
            Verdict::TooLittleTaken
        }
    }
}
