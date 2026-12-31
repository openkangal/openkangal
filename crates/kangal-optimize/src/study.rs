// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is searched and what for.

use crate::place::{choice, chosen};
use std::fmt;

/// A dimension or any other number that may change.
#[derive(Clone, Debug, PartialEq)]
pub struct Variable {
    pub name: String,
    pub low: f64,
    pub high: f64,
    /// Only values this far apart, counted from `low`: whole numbers, sheet
    /// gauges.
    pub step: Option<f64>,
    /// Its values are choices, counted from 0, that have no order: only
    /// [`Variable::of_choices`] makes one.
    is_choice: bool,
}

impl Variable {
    pub fn new(name: impl Into<String>, low: f64, high: f64) -> Variable {
        Variable {
            name: name.into(),
            low,
            high,
            step: None,
            is_choice: false,
        }
    }

    /// One of `count` choices, whose value is its number from 0: a
    /// material, a row of a table, a stock size.
    pub fn of_choices(name: impl Into<String>, count: usize) -> Variable {
        Variable {
            step: Some(1.0),
            is_choice: true,
            ..Variable::new(name, 0.0, count.max(1) as f64 - 1.0)
        }
    }

    /// How many choices there are; none: it is a range.
    pub fn choices(&self) -> Option<usize> {
        self.is_choice.then_some(self.high as usize + 1)
    }

    pub fn stepped(mut self, step: f64) -> Variable {
        self.step = Some(step);
        self
    }

    /// The value at `part` of the range, on a step if there are any.
    pub(crate) fn at(&self, part: f64) -> f64 {
        if let Some(count) = self.choices() {
            // One drawn as a part of a range: each choice has as much of it.
            let drawn = || (part.clamp(0.0, 1.0) * count as f64) as usize;
            return chosen(part).unwrap_or_else(drawn).min(count - 1) as f64;
        }
        let v = self.low + part.clamp(0.0, 1.0) * (self.high - self.low);
        match self.step {
            None => v,
            Some(step) => {
                let most = ((self.high - self.low) / step * (1.0 + 1e-12)).floor();
                self.low + ((v - self.low) / step).round().min(most) * step
            }
        }
    }

    pub(crate) fn part(&self, value: f64) -> f64 {
        if let Some(count) = self.choices() {
            let is_one = value >= 0.0 && value < count as f64;
            return if is_one {
                choice(value as usize)
            } else {
                f64::NAN
            };
        }
        (value - self.low) / (self.high - self.low)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sense {
    Least,
    Most,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Goal {
    pub name: String,
    pub sense: Sense,
}

/// A value that must stay on one side of a number.
#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    pub name: String,
    pub bound: f64,
    /// `Least`: at most the bound (a stress). `Most`: at least (a
    /// frequency).
    pub sense: Sense,
}

impl Limit {
    pub fn at_most(name: impl Into<String>, bound: f64) -> Limit {
        Limit {
            name: name.into(),
            bound,
            sense: Sense::Least,
        }
    }

    pub fn at_least(name: impl Into<String>, bound: f64) -> Limit {
        Limit {
            name: name.into(),
            bound,
            sense: Sense::Most,
        }
    }

    /// Whether `value` is allowed; a hair over is rounding.
    pub fn holds(&self, value: f64) -> bool {
        let slack = 1e-9 * self.bound.abs();
        match self.sense {
            Sense::Least => value <= self.bound + slack,
            Sense::Most => value >= self.bound - slack,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Study {
    pub variables: Vec<Variable>,
    /// One, or two whose trade-off is wanted.
    pub goals: Vec<Goal>,
    pub limits: Vec<Limit>,
}

/// Why a study cannot be searched.
#[derive(Clone, Debug, PartialEq)]
pub enum StudyError {
    NoVariable,
    /// The range of this variable is empty, or its step no part of it.
    Range(String),
    /// There must be one goal or two.
    Goals(usize),
    /// The bound of this limit is no number.
    Bound(String),
    /// Fewer points allowed than the first look needs.
    TooFewPoints {
        needed: usize,
    },
}

impl fmt::Display for StudyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StudyError::NoVariable => write!(f, "nothing may change; choose a dimension"),
            StudyError::Range(name) => {
                write!(
                    f,
                    "the range of {name} is empty, or its step does not fit it"
                )
            }
            StudyError::Goals(n) => write!(f, "{n} goals; one or two can be searched for"),
            StudyError::Bound(name) => write!(f, "the limit on {name} is no number"),
            StudyError::TooFewPoints { needed } => {
                write!(f, "too few points; {needed} are needed at least")
            }
        }
    }
}

impl std::error::Error for StudyError {}

impl Study {
    pub(crate) fn check(&self) -> Result<(), StudyError> {
        if self.variables.is_empty() {
            return Err(StudyError::NoVariable);
        }
        // One choice alone is no range, but nothing is wrong with it.
        for v in self.variables.iter().filter(|v| !v.is_choice) {
            let range = v.high - v.low;
            let sound = range.is_finite() && range > 0.0;
            let steps = v
                .step
                .is_none_or(|s| s > 0.0 && s <= range * (1.0 + 1e-12) && (range / s).is_finite());
            if !sound || !steps {
                return Err(StudyError::Range(v.name.clone()));
            }
        }
        if !(1..=2).contains(&self.goals.len()) {
            return Err(StudyError::Goals(self.goals.len()));
        }
        if let Some(l) = self.limits.iter().find(|l| !l.bound.is_finite()) {
            return Err(StudyError::Bound(l.name.clone()));
        }
        Ok(())
    }

    /// The nearest point that can be computed, as parts of the ranges.
    pub(crate) fn snap(&self, parts: &[f64]) -> Vec<f64> {
        let both = self.variables.iter().zip(parts);
        both.map(|(v, p)| v.part(v.at(*p))).collect()
    }

    /// Parts drawn from 0 to 1, with a choice where the variable has some.
    pub(crate) fn chosen(&self, parts: &[f64]) -> Vec<f64> {
        let both = self.variables.iter().zip(parts);
        both.map(|(v, p)| match v.choices() {
            Some(_) => v.part(v.at(*p)),
            None => *p,
        })
        .collect()
    }

    pub(crate) fn values(&self, parts: &[f64]) -> Vec<f64> {
        let both = self.variables.iter().zip(parts);
        both.map(|(v, p)| v.at(*p)).collect()
    }
}
