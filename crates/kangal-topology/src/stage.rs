// SPDX-License-Identifier: AGPL-3.0-or-later
//! What changes from round to round: the steepness of the edges, the penalty
//! and how far a round may go.

use crate::best::MET;
use crate::optimise::is_at_most;
use crate::problem::{Goal, Limit, Problem, Process};
use crate::shape::Edge;

/// Steepness of the edges, stage by stage.
const EDGES: [f64; 5] = [2.0, 4.0, 8.0, 16.0, 32.0];
/// Of a printed part and under a stress limit only so many: with the last
/// one a support comes and goes from round to round.
const DELICATE: usize = 4;
/// The penalty rises to its value over the first rounds of a crisp part.
const RISE: usize = 12;
/// Rounds between two looks at how the eroded part compares.
const COMPARE: usize = 8;
const COMPARE_LAST: usize = 2;
/// The most a number changes in a round, and the same over the width of the
/// edges: a round must not jump over them.
const WAY: f32 = 0.2;
const WAY_IN_EDGE: f64 = 1.5;
/// So many rounds of a part that is cut from the full block go no farther than
/// this: whole columns come away at once.
const SLOWLY: (usize, f32) = (10, 0.1);
/// Settled too when less than this part of the material moves in a round.
const MOVED: f64 = 0.002;

/// How far the edges have sharpened.
pub(crate) struct Stage {
    crisp: bool,
    /// Begins with an even grey. The lightest part begins nearly full, where
    /// a full penalty does no harm and limits can be judged from the start.
    grey: bool,
    /// Cut from the full block, slowly at first.
    cut: bool,
    /// See [`Stage::delicate`].
    delicate: bool,
    /// Keeps the first edges until the penalty has risen. Moving asymptotes
    /// start with short steps: a calm round there is no part that has settled.
    waits: bool,
    /// How many of [`EDGES`] are gone through.
    edges: usize,
    pub number: usize,
    rounds: usize,
    longest: usize,
    /// Rounds from the beginning.
    all: usize,
    change: f64,
}

impl Stage {
    pub fn new(problem: &Problem) -> Stage {
        let stress = match &problem.goal {
            Goal::Lightest { limits } => limits.iter().any(|l| matches!(l, Limit::Stress { .. })),
            Goal::Stiffest { .. } | Goal::Highest { .. } => false,
        };
        let delicate = stress || matches!(problem.shape.process, Process::Printed(_));
        let edges = if delicate { DELICATE } else { EDGES.len() };
        Stage {
            delicate,
            edges,
            crisp: problem.shape.crisp,
            grey: problem.shape.crisp && !matches!(problem.goal, Goal::Lightest { .. }),
            cut: matches!(problem.shape.process, Process::Cut(_)),
            waits: is_at_most(problem),
            number: 0,
            rounds: 0,
            longest: problem.run.rounds.div_ceil(edges),
            all: 0,
            change: problem.run.change,
        }
    }

    pub fn edge(&self, level: f64) -> Option<Edge> {
        self.crisp.then(|| Edge {
            level,
            steepness: EDGES[self.number],
        })
    }

    /// Whether the penalty still rises.
    pub fn rising(&self) -> bool {
        self.grey && self.all < RISE
    }

    /// Whether the part itself is computed instead of an eroded one, with
    /// edges less steep. An eroded support is gone at once with all that is
    /// printed on it, and the largest stress of an eroded part says little
    /// of that of the part.
    pub fn delicate(&self) -> bool {
        self.delicate
    }

    /// Whether the eroded part is compared with the part itself now.
    pub fn compares(&self) -> bool {
        // Often at the end, where it decides whether all is done.
        let last = self.number + 1 == self.edges;
        let every = if last { COMPARE_LAST } else { COMPARE };
        self.crisp && !self.delicate && self.all % every == 0
    }

    /// The problem with the penalty of this round.
    pub fn penalised(&self, problem: &Problem) -> Problem {
        let mut own = problem.clone();
        if self.rising() {
            let part = (self.all + 1) as f64 / RISE as f64;
            own.run.penalty = 1.0 + (own.run.penalty - 1.0) * part;
        }
        own
    }

    /// The most a number changes in this round.
    pub fn way(&self) -> f32 {
        let most = if self.cut && self.all < SLOWLY.0 {
            SLOWLY.1
        } else {
            WAY
        };
        if self.crisp {
            most.min((WAY_IN_EDGE / EDGES[self.number]) as f32)
        } else {
            most
        }
    }

    /// Whether the part has edges clear enough to measure a thickness.
    pub fn is_clear(&self) -> bool {
        if self.crisp {
            self.number > 0
        } else {
            self.all >= RISE
        }
    }

    /// After a round: goes on to steeper edges when little changes. Whether
    /// all is done.
    pub fn next(&mut self, change: f64, moved: f64, missed: f64) -> bool {
        self.rounds += 1;
        self.all += 1;
        let calm = change < self.change && missed < MET;
        if !self.crisp {
            return calm;
        }
        if self.number + 1 == self.edges {
            return calm || moved < MOVED && missed < MET && self.rounds > 1;
        }
        // The numbers behind steep edges never rest as much.
        let rests = change < 3.0 * self.change || moved < MOVED;
        if self.rounds >= self.longest || rests && !(self.waits && self.rising()) {
            self.number += 1;
            self.rounds = 0;
        }
        false
    }
}
