// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a flow is computed, and how the caller follows and stops it.

use crate::{Flow, FlowError, Means, Place};
use glam::DVec3;

/// How far and how carefully to compute.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// Rounds of a steady flow, or of each step in time, at most.
    pub rounds: usize,
    /// The flow is steady when the residuals are below this.
    pub tolerance: f64,
    /// Part of the new velocity taken each round of a steady flow, 0 to 1.
    pub relax: f64,
    /// `None`: steady.
    pub time: Option<Time>,
    /// Takes the upstream value alone for what the flow carries: robust, and
    /// smeared.
    pub first_order: bool,
    /// Of a flow over time whose eddies are to live: the value at a face is the plain half of
    /// its two cells, but for this part from upstream, 0 to 1; at cut cells, openings and
    /// before an outlet all comes from there. `None`: as a flow is carried without that.
    pub upstream: Option<f64>,
    /// Told with every round, so that a user sees them settle.
    pub watched: Vec<Watched>,
    /// A steady flow may end too when all that is watched changes by less than this part of
    /// it for two hundred rounds and little is out of balance; `None`: it may not.
    pub still: Option<f64>,
    /// A steady flow may end once all that is watched is known to this part of it: what a
    /// number still has to creep and the doubt of its mean together are less. `None`: it may
    /// not.
    pub within: Option<f64>,
    /// Begins with the upstream value alone for what the flow carries, until little is out
    /// of balance, and goes back at the first sign of growing: slower, for flows that blow up.
    pub careful: bool,
    /// What to begin with; `None`: at rest.
    pub start: Option<Start>,
}

/// Values in the cells to begin with. A list of another length than the cells
/// is left out, as an empty one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Start {
    pub velocity: Vec<DVec3>,
    pub pressure: Vec<f64>,
    pub temperature: Vec<f64>,
    pub k: Vec<f64>,
    pub omega: Vec<f64>,
    /// Of a flow that burns: as `Flow::burnt_start` gives it.
    pub burnt: Vec<[f64; 3]>,
    /// The parts of the gases of the case, each by cell.
    pub gases: Vec<Vec<f64>>,
}

/// A value to follow over the rounds.
#[derive(Clone, Debug, PartialEq)]
pub enum Watched {
    /// The force on these walls along a direction, N.
    Force {
        walls: Vec<Place>,
        along: DVec3,
    },
    /// What enters at a place, m³/s; of a gas that is pressed together kg/s.
    VolumeFlow(Place),
    /// Loss of total pressure from one place to another, Pa.
    PressureLoss(Place, Place),
    /// The pressure, Pa, and the speed, m/s, in the cell nearest to a point.
    Pressure(DVec3),
    Speed(DVec3),
}

impl Default for Options {
    fn default() -> Self {
        Options {
            rounds: 1500,
            tolerance: 1e-5,
            relax: 0.8,
            time: None,
            first_order: false,
            upstream: None,
            watched: Vec::new(),
            still: None,
            within: None,
            careful: false,
            start: None,
        }
    }
}

/// A flow followed in time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Time {
    /// s
    pub step: f64,
    pub steps: usize,
}

/// How the steps in time go, and what is gathered on the way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct March {
    /// Each step as long as its error allows; `Time::step` is then where they begin to be
    /// looked for and `Time::steps` of them how long all lasts. `None`: all alike.
    pub by_error: Option<ByError>,
    /// The times at which the flow is handed on, s, in order; steps that are found end there.
    pub keep: Vec<f64>,
    /// From when on means are taken, s; `None`: none are.
    pub means_from: Option<f64>,
    /// Frequencies at which the swing of the pressure is told everywhere, with the means, Hz.
    pub tones: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ByError {
    /// What one step may do wrong, over the speed of the flow.
    pub tolerance: f64,
    /// Cells the flow may cross in a step.
    pub crossed: f64,
}

/// A flow that was followed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marched {
    /// At the end.
    pub flow: Flow,
    pub means: Option<Means>,
    pub steps: usize,
    /// Steps that were computed again with a shorter one.
    pub thrown: usize,
    /// Steps that could not get shorter and were taken with a larger error.
    pub forced: usize,
    /// s.
    pub shortest: f64,
    pub longest: f64,
    /// Of a gas that is pressed together: cells sound crosses in the longest step.
    pub crossed: f64,
}

impl March {
    pub(crate) fn check(&self) -> Result<(), FlowError> {
        let above = |v: f64| v > 0.0 && v.is_finite();
        let wrong = [
            (
                (self.by_error).is_some_and(|b| !(above(b.tolerance) && above(b.crossed))),
                "the error of a step",
            ),
            (
                self.keep.windows(2).any(|k| k[0] >= k[1]),
                "the moments, which have to follow each other",
            ),
            (
                (self.means_from).is_some_and(|t| !(t >= 0.0 && t.is_finite())),
                "the time the means begin at",
            ),
            (!self.tones.iter().all(|f| above(*f)), "a frequency"),
        ];
        match wrong.into_iter().find(|w| w.0) {
            Some((_, name)) => Err(FlowError::BadInput(name)),
            None => Ok(()),
        }
    }
}

/// One round, as told to the caller.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Round {
    pub round: usize,
    /// s; zero in a steady flow.
    pub time: f64,
    /// Fluid that appears or vanishes in cells, over what passes through.
    pub mass: f64,
    /// Forces that do not balance, over those at work.
    pub momentum: f64,
    /// The same for heat; zero without.
    pub energy: f64,
    /// The largest velocity, m/s: grows without end when a flow blows up.
    pub fastest: f64,
    /// The values of `Options::watched`, in their order.
    pub watched: Vec<f64>,
}

impl Round {
    /// The largest of what does not balance; not a number when one of them is
    /// none, so that no flow ends as settled by it.
    pub fn worst(&self) -> f64 {
        kangal_field::largest([self.mass, self.momentum, self.energy])
    }
}

/// Follows a computation from outside.
pub struct Watch<'a> {
    /// Asked every round.
    pub stopped: &'a dyn Fn() -> bool,
    /// Told after every round.
    pub round: &'a mut dyn FnMut(&Round),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_with_what_is_no_number_never_balances() {
        let round = |mass, momentum, energy| Round {
            mass,
            momentum,
            energy,
            ..Round::default()
        };
        assert_eq!(round(1e-3, 3e-3, 2e-3).worst(), 3e-3);
        let none = f64::NAN;
        for r in [
            round(none, 1e-9, 1e-9),
            round(1e-9, none, 1e-9),
            round(1e-9, 1e-9, none),
        ] {
            assert!(r.worst().is_nan());
        }
    }
}
