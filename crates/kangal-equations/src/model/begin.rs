// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first values. What the text fixes holds; for the rest the starts that
//! are given change as little as the equations allow.

use super::{small, Model, Seat, ROUNDS};
use crate::expr::{less, number, value, E};
use crate::solve::least_change;
use crate::EquationError;

/// How easily a value is given up: a start that was typed, one that was not,
/// and an unknown that is no state.
const TYPED: f64 = 1e-4;
const FREE: f64 = 1.0;
const FOLLOWS: f64 = 1e8;

/// Rounds in which truths may change because of what they change.
const TRUTHS: usize = 50;

impl Model {
    /// The model at 0 s with these inputs.
    pub fn begin(&self, inputs: &[f64]) -> Result<Seat, EquationError> {
        if inputs.len() != self.inputs.len() {
            return EquationError::model("the model has another number of inputs");
        }
        let unknowns = &self.flat.unknowns;
        let mut seat = Seat {
            t: 0.0,
            inputs: inputs.to_vec(),
            states: self
                .sorted
                .states
                .iter()
                .map(|s| unknowns[*s].start)
                .collect(),
            kept: self.first_kept(),
            values: unknowns.iter().map(|u| u.start).collect(),
        };
        for _ in 0..TRUTHS {
            self.fit(&mut seat)?;
            if !self.stand_as_now(&mut seat) {
                self.remember(&mut seat);
                return Ok(seat);
            }
        }
        EquationError::unsolved("at the start the conditions of the model change without end")
    }

    fn fit(&self, seat: &mut Seat) -> Result<(), EquationError> {
        if self.sorted.kept_to.is_empty() && self.flat.first.is_empty() {
            return self.solve(seat);
        }
        for (i, v) in self.inputs.iter().zip(&seat.inputs) {
            seat.values[*i] = *v;
        }
        let unknowns = &self.flat.unknowns;
        let is_open = |i: &usize| !unknowns[*i].is_input && !unknowns[*i].is_gone;
        let open: Vec<usize> = (0..unknowns.len()).filter(is_open).collect();
        let weight = |i: &usize| {
            let u = &unknowns[*i];
            match (u.slope.is_some(), u.has_start) {
                (false, _) => FOLLOWS,
                (true, false) => FREE,
                (true, true) => TYPED * u.start.abs().max(1.0).powi(2),
            }
        };
        let weights: Vec<f64> = open.iter().map(weight).collect();
        let fixed = open.iter().filter(|i| unknowns[**i].is_fixed);
        let fixed = fixed.map(|i| less(value(*i), number(unknowns[*i].start)));
        let mut all: Vec<E> = self.sorted.rows.iter().map(|r| r.e.clone()).collect();
        all.extend(self.flat.first.iter().map(|f| f.0.clone()));
        all.extend(fixed);
        for _ in 0..ROUNDS {
            let l = self.look(seat, Some(self.stand(&seat.kept)));
            let off: Vec<f64> = all.iter().map(|e| -l.at(e)).collect();
            let slopes = all
                .iter()
                .map(|e| open.iter().map(|i| l.slope(e, *i).1).collect());
            let slopes: Vec<Vec<f64>> = slopes.collect();
            let own = least_change(&slopes, &weights, &off);
            let Some(change) = own.filter(|_| off.iter().all(|v| v.is_finite())) else {
                break;
            };
            let from: Vec<f64> = open.iter().map(|i| seat.values[*i]).collect();
            for (i, c) in open.iter().zip(&change) {
                seat.values[*i] += c;
            }
            if small(&from, &change, 1e-9) {
                let states = seat.states.iter_mut().zip(&self.sorted.states);
                for (v, s) in states {
                    *v = seat.values[*s];
                }
                self.put_back(seat)?;
                return self.solve(seat);
            }
        }
        EquationError::unsolved(
            "no values are found that the model can begin with: too much is fixed at the start, or a \
             start is far from what fits",
        )
    }
}
