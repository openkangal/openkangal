// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rounds in which the temperatures of a slice settle, and the heat that
//! goes through each condition then.

use super::system::System;
use crate::curve::Moment;
use crate::settle::largest;
use crate::{HeatError, SolveOptions};
use kangal_linsolve::Analysis;

/// Heat the bodies take up in a stage of a step: `(heat between `from` and
/// now) / time - known` at each node.
pub(super) struct Storing<'a> {
    pub from: &'a [f64],
    pub time: f64,
    pub known: &'a [f64],
}

impl Storing<'_> {
    /// mW each node takes up when it is at `t`.
    pub fn taken(&self, system: &System, t: &[f64]) -> Vec<f64> {
        let warmed = system.warmed(self.from, t).into_iter().zip(self.known);
        warmed.map(|(q, known)| q / self.time - known).collect()
    }
}

/// The heat (mW) through each condition into the bodies, of each source, and
/// what the bodies take up.
#[derive(Clone, Debug)]
pub(super) struct Flows {
    pub conditions: Vec<f64>,
    pub sources: Vec<f64>,
    pub stored: f64,
    pub rounding: f64,
}

pub(super) struct Settler<'s, 'o> {
    pub system: &'s System<'s>,
    options: SolveOptions<'o>,
    linear: bool,
    /// Of the equations, whose structure stays.
    analysis: Option<Analysis>,
}

impl<'s, 'o> Settler<'s, 'o> {
    pub fn new(system: &'s System<'s>, options: &SolveOptions<'o>) -> Settler<'s, 'o> {
        Settler {
            system,
            options: *options,
            linear: system.is_linear(),
            analysis: None,
        }
    }

    /// Brings `t` to the state in balance at `moment`, and tells how often the
    /// equations were solved.
    pub fn settle(
        &mut self,
        moment: Moment,
        storing: Option<&Storing>,
        t: &mut [f64],
    ) -> Result<usize, HeatError> {
        let system = self.system;
        for (n, t) in t.iter_mut().enumerate() {
            if let Some(held) = system.held(n, moment) {
                *t = held;
            }
        }
        if system.free == 0 {
            return Ok(0);
        }
        let mut last = vec![0.0; system.free];
        let (mut before, mut part) = (f64::MAX, 1.0f64);
        for round in 1..=self.options.rounds {
            if (self.options.stopped)() {
                return Err(HeatError::Stopped);
            }
            let mut change = self.change(moment, storing, t)?;
            let size = largest(&change);
            if !size.is_finite() {
                break;
            }
            // Swinging to and fro: go only part of the way.
            let back: f64 = change.iter().zip(&last).map(|(a, b)| a * b).sum();
            if back < 0.0 && size > 0.5 * before {
                part = (0.5 * part).max(0.1);
            }
            change.iter_mut().for_each(|c| *c *= part);
            for (t, row) in t.iter_mut().zip(&system.row) {
                if let Some(row) = row {
                    *t += change[*row as usize];
                }
            }
            if self.linear || size <= self.options.settled {
                return Ok(round);
            }
            (last, before) = (change, size);
        }
        Err(HeatError::NotSettled {
            time: None,
            change: before,
        })
    }

    /// The change that would bring the free nodes into balance if the equations
    /// stayed as they are at `t`.
    fn change(
        &mut self,
        moment: Moment,
        storing: Option<&Storing>,
        t: &[f64],
    ) -> Result<Vec<f64>, HeatError> {
        let system = self.system;
        let mut a = system.assemble(moment, t)?;
        if let Some(s) = storing {
            let taken = s.taken(system, t);
            let capacity = system.capacity(s.from, t);
            for (n, row) in system.row.iter().enumerate() {
                a.net[n] -= taken[n];
                if let Some(row) = row {
                    let row = *row as usize;
                    a.matrix.push(row, row, capacity[n] / s.time);
                }
            }
        }
        let missing = system.row.iter().zip(&a.net);
        let missing = missing.filter_map(|(row, q)| row.map(|_| *q));
        let missing: Vec<f64> = missing.collect();
        let matrix = a.matrix.to_csr();
        let analysis = match self.analysis.take() {
            Some(analysis) => analysis,
            None => Analysis::of(&matrix)?,
        };
        let factor = analysis.factor(&matrix, self.options.stopped)?;
        self.analysis = Some(analysis);
        Ok(factor.solve(&missing)?)
    }

    /// How the heat goes with the bodies at `t`. A condition that gives a
    /// temperature brings whatever its nodes miss.
    pub fn flows(
        &self,
        moment: Moment,
        t: &[f64],
        storing: Option<&Storing>,
    ) -> Result<Flows, HeatError> {
        let a = self.system.assemble(moment, t)?;
        let taken = storing.map(|s| s.taken(self.system, t));
        let mut conditions = a.conditions;
        for (n, hold) in self.system.holds.iter().enumerate() {
            if let Some(c) = hold {
                let taken = taken.as_ref().map_or(0.0, |q| q[n]);
                conditions[*c as usize] += taken - a.net[n];
            }
        }
        Ok(Flows {
            conditions,
            sources: a.sources,
            stored: taken.map_or(0.0, |q| q.iter().sum()),
            rounding: a.rounding,
        })
    }
}
