// SPDX-License-Identifier: AGPL-3.0-or-later
//! A crack in a wall under a load that stands still: does it hold, how much
//! more load, and how large could it be (docs/design/cracks.md).

use crate::collapse::reference_stress;
use crate::crack::{check, Crack, Wall};
use crate::diagram::{Judged, Limit, Strength};
use crate::doubt::Doubt;
use crate::error::CrackError;
use crate::hand;
use crate::stress::Stress;

/// Above this part of the yield strength the wall yields far around the
/// front.
const ELASTIC: f64 = 0.8;
/// A crack is made larger by this part at a time while its critical size is
/// looked for, then the last step is halved so often.
const STEP: f64 = 0.02;
const HALVES: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub crack: Crack,
    pub wall: Wall,
    pub stress: Stress,
    pub limit: Limit,
}

/// What a case gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// Angle of the ellipse and K1 (MPa·√mm) along the front.
    pub front: Vec<[f64; 2]>,
    /// The largest of them.
    pub most: f64,
    /// MPa.
    pub reference_stress: f64,
    pub judged: Judged,
    pub critical: Critical,
    pub doubts: Vec<Doubt>,
}

/// How large a crack of the same shape and proportions could be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Critical {
    /// It breaks at this size.
    Breaks(Crack),
    /// It still holds when it is through the wall: what is inside leaks out
    /// before the part breaks.
    Through(Crack),
    /// This one breaks already.
    Passed,
    /// No crack that fits in the wall breaks it.
    Never,
}

impl Case {
    pub(crate) fn with(&self, crack: Crack) -> Case {
        Case {
            crack,
            ..self.clone()
        }
    }

    pub fn check(&self) -> Result<(), CrackError> {
        check(&self.crack, &self.wall)?;
        self.limit.check()?;
        match self.stress.is_sound() {
            true => Ok(()),
            false => Err(CrackError::Input("the stress")),
        }
    }

    fn front(&self) -> Vec<[f64; 2]> {
        let s = self.stress.on_crack(&self.crack, &self.wall);
        hand::along(&self.crack, &self.wall, s)
    }

    /// Under `load` times its stress; the case is known to be sound.
    pub(crate) fn judge(&self, load: f64) -> Judged {
        let k = self
            .front()
            .iter()
            .map(|p| p[1])
            .fold(0.0, kangal_field::larger);
        let reference = reference_stress(&self.crack, &self.wall, &self.stress);
        self.limit.judge(load * k, load * reference)
    }

    pub fn answer(&self) -> Result<Answer, CrackError> {
        self.check()?;
        let front = self.front();
        let most = front.iter().map(|p| p[1]).fold(0.0, kangal_field::larger);
        let reference = reference_stress(&self.crack, &self.wall, &self.stress);
        let judged = self.limit.judge(most, reference);
        if judged.safety.is_nan() {
            return Err(CrackError::NoNumber);
        }
        let mut doubts = hand::doubts(&self.crack, &self.wall, &self.stress);
        let yields = |s: Strength| reference > ELASTIC * s.yields;
        if self.limit.strength.is_none_or(yields) {
            doubts.push(match self.limit.strength {
                Some(_) => Doubt::LargeYielding,
                None => Doubt::NoStrength,
            });
        }
        Ok(Answer {
            front,
            most,
            reference_stress: reference,
            judged,
            critical: self.critical(),
            doubts,
        })
    }

    fn critical(&self) -> Critical {
        if !self.judge(1.0).holds() {
            return Critical::Passed;
        }
        let holds = |times: f64| {
            let now = self.with(self.crack.scaled(times));
            now.check().is_ok() && now.judge(1.0).holds()
        };
        let mut low = 1.0;
        let mut high = 1.0;
        while holds(high) {
            (low, high) = (high, high * (1.0 + STEP));
        }
        for _ in 0..HALVES {
            let middle = 0.5 * (low + high);
            match holds(middle) {
                true => low = middle,
                false => high = middle,
            }
        }
        let last = self.crack.scaled(low);
        // It stopped at the wall, at the width or where it breaks.
        let next = self.with(self.crack.scaled(high));
        match next.check() {
            Ok(()) => Critical::Breaks(last),
            Err(CrackError::TooDeep) => Critical::Through(last),
            Err(_) => Critical::Never,
        }
    }
}
