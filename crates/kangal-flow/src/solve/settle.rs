// SPDX-License-Identifier: AGPL-3.0-or-later
//! How hard the rounds of a steady flow are held back, by how they have fared. As long as
//! nothing grows they go as they always do. When a flow blows up, or gets worse for long, it
//! goes back to the best state that was kept and on from there with shorter steps; after two
//! such setbacks, or from the start where that is asked for, what the flow carries is taken
//! from upstream alone until little is out of balance. None of it changes the flow that comes
//! out: the hold is no force on a flow at rest, and the end is always computed in full.

use super::rounds::Solver;
use super::{Medium, State};
use crate::scheme::KeptValue;
use crate::turbulence::KeptModel;
use crate::FlowError;
use glam::DVec3;

/// A remainder this many times the least so far, for so many rounds, is no swinging any more.
const WORSE: f64 = 4.0;
const TRIED: usize = 20;
/// Only above this: a flow nearly at rest may swing as it likes.
const LARGE: f64 = 0.1;
const LARGE_CAREFUL: f64 = 1e-2;
/// Below this the flow is far enough for the full scheme.
const NEAR: f64 = 1e-2;
/// The hold right after a setback, over the one it comes down to, and how fast it does.
const SHORTER: f64 = 10.0;
const LONGER: f64 = 0.95;
/// The part of a remainder at which the state is kept again.
const BETTER: f64 = 0.5;
/// Near its end a flow that has not come nearer by this part for so many rounds goes to and fro
/// between two states: a stronger hold lets it rest, up to this many times the usual one.
const NEARER: f64 = 0.98;
const STUCK: usize = 200;
const STRONGEST: f64 = 8.0;
/// Setbacks before the scheme gets simple, and before nothing more is tried.
const SIMPLER: usize = 2;
const MOST: usize = 5;

/// The state of a solver between two rounds: all that a round begins from.
pub(super) struct Kept {
    state: State,
    medium: Medium,
    viscosity: [Vec<f64>; 2],
    rises: Vec<f64>,
    heat: Option<(KeptValue, f64)>,
    gases: Vec<KeptValue>,
    stirred: Option<KeptModel>,
    acting: Vec<f64>,
    passing: Vec<f64>,
    pressed: Option<f64>,
}

impl Kept {
    pub fn of(s: &Solver) -> Kept {
        Kept {
            state: s.state.clone(),
            medium: s.medium.clone(),
            viscosity: [s.viscosity.clone(), s.viscosity_at.clone()],
            rises: s.rises.clone(),
            heat: s.heat.as_ref().map(|h| h.keep()),
            gases: s.gases.as_ref().map_or(Vec::new(), |g| g.keep()),
            stirred: s.stirred.as_ref().map(|t| t.model.keep()),
            acting: s.acting.clone(),
            passing: s.passing.clone(),
            pressed: s.pressed,
        }
    }

    pub fn back(&self, s: &mut Solver) {
        s.state.clone_from(&self.state);
        s.medium.clone_from(&self.medium);
        s.viscosity.clone_from(&self.viscosity[0]);
        s.viscosity_at.clone_from(&self.viscosity[1]);
        s.rises.clone_from(&self.rises);
        if let (Some(h), Some(kept)) = (&mut s.heat, &self.heat) {
            h.back(kept);
        }
        if let Some(g) = &mut s.gases {
            g.back(&self.gases);
        }
        if let (Some(t), Some(kept)) = (&mut s.stirred, &self.stirred) {
            t.model.back(kept);
        }
        s.acting.clone_from(&self.acting);
        s.passing.clone_from(&self.passing);
        s.pressed = self.pressed;
        s.forget();
    }
}

pub(super) struct Settle {
    /// Of a flow that burns nothing is kept: it has ways of its own to calm down.
    kept: Option<Kept>,
    /// The remainder of what is kept, the least so far, and for how many rounds it has been
    /// far worse.
    kept_at: f64,
    low: f64,
    worse: usize,
    setbacks: usize,
    /// What the hold comes down to.
    least: f64,
    large: f64,
    /// The least remainder of late, and for how many rounds it has stood.
    stood: (f64, usize),
}

impl Settle {
    pub fn new(s: &mut Solver) -> Settle {
        let careful = s.options.careful;
        s.rough = careful;
        Settle {
            kept: s.burning.is_none().then(|| Kept::of(s)),
            kept_at: f64::INFINITY,
            low: f64::INFINITY,
            worse: 0,
            setbacks: 0,
            least: 1.0,
            large: if careful { LARGE_CAREFUL } else { LARGE },
            stood: (f64::INFINITY, 0),
        }
    }

    /// The flow blew up with `why`: goes back when there is still something to try.
    pub fn blown_up(&mut self, s: &mut Solver, why: FlowError) -> Result<(), FlowError> {
        if !matches!(why, FlowError::Diverged(_)) || self.kept.is_none() {
            return Err(why);
        }
        let at = s.fastest_at();
        if self.set_back(s) {
            return Ok(());
        }
        Err(FlowError::BlewUp {
            rounds: s.rounds.len(),
            at,
        })
    }

    /// Takes note of what a round left.
    pub fn after(&mut self, s: &mut Solver, remainder: f64) {
        if self.kept.is_none() {
            return;
        }
        if remainder.is_nan() {
            self.set_back(s);
            return;
        }
        self.unstick(remainder);
        s.slower = (s.slower * LONGER).max(self.least);
        let grows = remainder > WORSE * self.low && remainder > self.large;
        self.worse = if grows { self.worse + 1 } else { 0 };
        self.low = self.low.min(remainder);
        if self.worse >= TRIED && self.set_back(s) {
            return;
        }
        if s.rough && remainder < NEAR {
            // The full scheme begins with a larger remainder than this one ended with.
            s.rough = false;
            (self.low, self.kept_at) = (f64::INFINITY, f64::INFINITY);
            self.kept = Some(Kept::of(s));
            return;
        }
        if remainder < BETTER * self.kept_at {
            (self.kept, self.kept_at) = (Some(Kept::of(s)), remainder);
        }
    }

    fn unstick(&mut self, remainder: f64) {
        self.stood = match self.stood {
            (least, _) if remainder < NEARER * least => (remainder, 0),
            (least, rounds) => (least, rounds + 1),
        };
        if self.stood.1 >= STUCK && remainder < NEAR && self.least < STRONGEST {
            self.least *= 2.0;
            self.stood = (f64::INFINITY, 0);
        }
    }

    /// Back to what was kept, with shorter steps from now on; false when that was tried often
    /// enough.
    fn set_back(&mut self, s: &mut Solver) -> bool {
        self.worse = 0;
        let Some(kept) = self.kept.as_ref().filter(|_| self.setbacks < MOST) else {
            return false;
        };
        kept.back(s);
        self.setbacks += 1;
        self.least *= 2.0;
        s.slower = SHORTER * self.least;
        self.low = self.kept_at;
        if self.setbacks >= SIMPLER {
            s.rough = true;
        }
        true
    }
}

/// The part `relax` of a new value, when its hold is so many times as strong.
pub(super) fn eased(relax: f64, slower: f64) -> f64 {
    match slower > 1.0 {
        true => relax / (relax + (1.0 - relax) * slower),
        // To the last digit what it always was.
        false => relax,
    }
}

impl Solver<'_> {
    /// Where the flow is fastest, or no number any more.
    fn fastest_at(&self) -> DVec3 {
        let speed = |u: &DVec3| match u.length() {
            v if v.is_nan() => f64::INFINITY,
            v => v,
        };
        let all = self.state.u.iter().map(speed).enumerate();
        let most = all.max_by(|a, b| a.1.total_cmp(&b.1));
        most.map_or(DVec3::ZERO, |(i, _)| self.cells.centre[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stronger_hold_takes_less_of_the_new() {
        assert_eq!(eased(0.8, 1.0), 0.8);
        // The hold of 0.8 is a quarter of what is carried away; twice that is a half.
        assert!((eased(0.8, 2.0) - 2.0 / 3.0).abs() < 1e-15);
        assert!(eased(0.8, 20.0) < 0.2);
    }
}
