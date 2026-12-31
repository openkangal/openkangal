// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a motion gives.

use super::super::{Balance, Outcome};

/// Energies and work since the time began.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Work {
    /// Of the motion at the start and of the strain the static start left.
    pub start: f64,
    /// Done by loads, beds and moved supports.
    pub loads: f64,
    pub kinetic: f64,
    pub elastic: f64,
    /// Taken by plastic flow, in the static start too.
    pub plastic: f64,
    /// Taken by the damping asked for.
    pub damping: f64,
}

impl Work {
    pub fn given(&self) -> f64 {
        self.start + self.loads
    }

    pub fn found(&self) -> f64 {
        self.kinetic + self.elastic + self.plastic + self.damping
    }
}

/// A step in time. Its entry in the history has the rest.
#[derive(Clone, Debug, PartialEq)]
pub struct MotionPoint {
    /// s.
    pub time: f64,
    /// The number of its entry in the history of the outcome.
    pub history: usize,
    /// The length of the step that led here, s.
    pub step: f64,
    pub work: Work,
    /// Mass times speed of everything.
    pub momentum: [f64; 3],
    /// The speed of each watched node.
    pub watched: Vec<[f64; 3]>,
}

/// The static start and the motion after it.
#[derive(Clone, Debug)]
pub struct MotionOutcome {
    /// All steps, those of the static start first. In a limit of the motion
    /// the stage is the one after the last, and the part that of the time.
    pub outcome: Outcome,
    /// The steps in time; the first is the start. Empty when the static start
    /// did not come to its end.
    pub points: Vec<MotionPoint>,
    /// For every kept state the speed of all nodes, body by body, three
    /// values each; zero for those of the static start.
    pub velocities: Vec<Vec<Vec<f64>>>,
}

impl MotionOutcome {
    /// The energy that the method took or made up.
    pub fn balance(&self) -> Balance {
        let each = self.points.iter();
        let told = each.map(|p| [p.time, p.work.found(), p.work.given()]);
        Balance::of(told)
    }

    /// The same as a part of what was given. Below 1 % is good; above 5 % the
    /// steps are too long.
    pub fn lost(&self) -> f64 {
        self.balance().share()
    }
}
