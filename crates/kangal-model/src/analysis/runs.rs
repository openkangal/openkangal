// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a study over its computations (docs/design/
//! analysis-results-kept.md, "Over the computations"): what each of them gave,
//! the last one among them, kept with the document. The fields are not kept,
//! only numbers.

use super::{Solution, Study, Values};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What one computation gave.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StudyRun {
    /// Counted from 1; it stays when others are forgotten.
    pub number: u32,
    /// That of its solution: what it was computed from.
    pub stamp: String,
    pub nodes: usize,
    pub elements: usize,
    /// By the ids of what the kind gives, and `mass` and `safety`; in the
    /// unit each is held in.
    pub numbers: BTreeMap<String, Vec<f64>>,
}

impl StudyRun {
    /// The number `id` of it, or the one at `place` of a list.
    pub fn number_at(&self, id: &str, place: usize) -> Option<f64> {
        self.numbers.get(id)?.get(place).copied()
    }
}

/// A longer list than this has a value for each step or place, which says
/// nothing beside that of another computation; of modes the first ones count.
const LONGEST: usize = 12;

impl Study {
    /// So many computations are kept; then the oldest goes.
    pub const RUNS: usize = 100;

    /// Takes over `solution`, and its numbers with those worked out beside it
    /// (`mass`, `safety`) as a computation of its own. One computed from the
    /// same as the last takes its place.
    pub fn keep_solution(&mut self, solution: Solution, beside: &[(&str, f64)]) {
        let given = self.kind.about().gives.numbers.iter();
        let of_kind = given.map(|g| (g.id.to_owned(), told(&solution, g.read(&solution.values))));
        let mut numbers: BTreeMap<String, Vec<f64>> = of_kind.collect();
        for (id, v) in beside {
            numbers.entry((*id).to_owned()).or_insert_with(|| vec![*v]);
        }
        numbers.retain(|_, v| !v.is_empty() && v.iter().all(|v| v.is_finite()));
        let again = self.runs.last().is_some_and(|r| r.stamp == solution.stamp);
        let before = if again { self.runs.pop() } else { None };
        let number = before.map_or_else(
            || self.runs.last().map_or(1, |r| r.number + 1),
            |same| same.number,
        );
        self.runs.push(StudyRun {
            number,
            stamp: solution.stamp.clone(),
            nodes: solution.nodes,
            elements: solution.elements,
            numbers,
        });
        let too_many = self.runs.len().saturating_sub(Self::RUNS);
        self.runs.drain(..too_many);
        self.solution = Some(solution);
    }
}

/// What of a list is kept.
fn told(solution: &Solution, mut values: Vec<f64>) -> Vec<f64> {
    let modes = matches!(solution.values, Values::Frequency(_) | Values::Buckling(_));
    if values.len() > LONGEST {
        values.truncate(if modes { LONGEST } else { 0 });
    }
    values
}

#[cfg(test)]
#[path = "runs_tests.rs"]
mod tests;
