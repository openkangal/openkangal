// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points and what came out of them.

use crate::study::{Sense, Study};

/// The values a point gave.
#[derive(Clone, Debug, PartialEq)]
pub struct Values {
    /// In the order of the study's goals.
    pub goals: Vec<f64>,
    /// In the order of its limits.
    pub limits: Vec<f64>,
    /// How each of the goals and then of the limits changes for 1 more of
    /// each variable, where it is known; empty: nowhere.
    pub slopes: Vec<Option<Vec<f64>>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Values(Values),
    /// The point could not be computed (the part did not rebuild, the mesh
    /// failed), and why. The search keeps some distance.
    Failed(String),
    /// A limit of time or memory, or a stop, ended the computation, and
    /// which. It says nothing of the point, nor of those about it.
    Unfinished(String),
    /// It is certain that there is no such design, and why. Those farther
    /// out the same way are not tried.
    Refused(String),
}

impl Answer {
    pub fn of(goals: &[f64], limits: &[f64]) -> Answer {
        Answer::Values(Values {
            goals: goals.to_vec(),
            limits: limits.to_vec(),
            slopes: Vec::new(),
        })
    }

    /// The same with the slopes ([`Values::slopes`]).
    pub fn with_slopes(mut self, slopes: Vec<Option<Vec<f64>>>) -> Answer {
        if let Answer::Values(v) = &mut self {
            v.slopes = slopes;
        }
        self
    }
}

/// A computed point.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    /// The values of the variables.
    pub at: Vec<f64>,
    pub answer: Answer,
    /// Whether all limits hold.
    pub allowed: bool,
}

impl Point {
    pub fn values(&self) -> Option<&Values> {
        match &self.answer {
            Answer::Values(v) => Some(v),
            Answer::Failed(_) | Answer::Unfinished(_) | Answer::Refused(_) => None,
        }
    }

    /// The goals turned so that less is better.
    pub(crate) fn costs(&self, study: &Study) -> Option<Vec<f64>> {
        let own = study.goals.iter().zip(&self.values()?.goals);
        Some(own.map(|(g, v)| signed(g.sense, *v)).collect())
    }

    /// How far the limits are passed in all, as parts of their bounds.
    pub(crate) fn passed(&self, study: &Study) -> Option<f64> {
        let own = study.limits.iter().zip(&self.values()?.limits);
        Some(
            own.map(|(l, v)| {
                let over = signed(l.sense, v - l.bound);
                over.max(0.0) / l.bound.abs().max(1e-300)
            })
            .sum(),
        )
    }
}

pub(crate) fn signed(sense: Sense, v: f64) -> f64 {
    match sense {
        Sense::Least => v,
        Sense::Most => -v,
    }
}
