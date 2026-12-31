// SPDX-License-Identifier: AGPL-3.0-or-later
//! One model by itself over time: which values it is given, how long it runs
//! and what is written down. All of it is checked against the description
//! before anything of the package is unpacked.

use crate::description::{Description, Role};
use crate::together::{self, Member, Steps, Way};
use crate::PackedError;
use serde::{Deserialize, Serialize};

/// Numbers written down in one run.
const MOST_NUMBERS: usize = 20_000_000;

/// What is asked for. What is left out is as the maker of the model has it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub start: Option<f64>,
    pub stop: Option<f64>,
    /// Between two exchanges, s.
    pub step: Option<f64>,
    pub tolerance: Option<f64>,
    pub given: Vec<Given>,
    /// Names of what is written down; empty: all outputs that are one number.
    pub wanted: Vec<String>,
}

/// A value for a variable, in the unit of the model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Given {
    pub name: String,
    /// Times and values, straight between them and level beyond. Only an
    /// input can have more than one.
    pub points: Vec<[f64; 2]>,
}

/// What came out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Course {
    pub names: Vec<String>,
    pub times: Vec<f64>,
    /// For each time the values in the order of the names.
    pub values: Vec<Vec<f64>>,
    /// The model wanted the end before the time was over.
    pub ended: bool,
}

/// A run that fits a model: variables by their places.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub steps: Steps,
    pub tolerance: Option<f64>,
    /// Set once, before the start.
    pub starts: Vec<(usize, f64)>,
    /// Inputs that change, set before every step.
    pub inputs: Vec<(usize, Vec<[f64; 2]>)>,
    pub wanted: Vec<usize>,
}

impl Run {
    pub fn plan(&self, of: &Description) -> Result<Plan, PackedError> {
        let unfit = |why: String| Err(PackedError::Unfit(why));
        let own = of.experiment;
        let start = self.start.or(own.start).unwrap_or(0.0);
        let Some(stop) = self.stop.or(own.stop) else {
            return unfit("it does not say how long it runs: give an end".into());
        };
        let step = self.step.or(own.step);
        let step = step.unwrap_or((stop - start) / 100.0);
        let steps = Steps { start, stop, step };
        let count = steps.count()?;
        let any_step = of.in_step.as_ref().is_some_and(|k| k.any_step);
        if !any_step && !steps.is_whole() {
            return unfit(format!(
                "it takes only equal steps, and {} s is no whole number of {step} s",
                stop - start
            ));
        }
        let tolerance = self.tolerance.or(own.tolerance);
        if tolerance.is_some_and(|t| !(t > 0.0 && t < 1.0)) {
            return unfit("a tolerance lies between 0 and 1".into());
        }
        let (mut starts, mut inputs) = (Vec::new(), Vec::new());
        for given in &self.given {
            let place = of.variables.iter().position(|v| v.name == given.name);
            let Some(place) = place else {
                return unfit(format!("it has no variable {}", given.name));
            };
            let v = &of.variables[place];
            if !v.can_be_set() {
                return unfit(format!("{} cannot be given a value", v.name));
            }
            if starts.iter().any(|(p, _)| *p == place) {
                return unfit(format!("{} is given twice", v.name));
            }
            let Some(first) = given.points.first() else {
                return unfit(format!("{} is given no value", v.name));
            };
            let in_order = given.points.windows(2).all(|p| p[0][0] < p[1][0]);
            if !in_order || given.points.iter().flatten().any(|v| !v.is_finite()) {
                return unfit(format!("the times of {} do not follow each other", v.name));
            }
            for [_, value] in &given.points {
                let below = v.min.is_some_and(|min| *value < min);
                if below || v.max.is_some_and(|max| *value > max) {
                    return unfit(format!("{value} is out of the range of {}", v.name));
                }
            }
            if given.points.len() == 1 {
                starts.push((place, first[1]));
            } else if v.role == Role::Input {
                starts.push((place, at(&given.points, start)));
                inputs.push((place, given.points.clone()));
            } else {
                return unfit(format!("{} cannot change over time", v.name));
            }
        }
        let mut wanted = Vec::new();
        for name in &self.wanted {
            match of.variables.iter().position(|v| v.name == *name) {
                Some(p) if of.variables[p].sort.is_number() && !of.variables[p].is_list => {
                    wanted.push(p);
                }
                Some(_) => return unfit(format!("{name} is not one number")),
                None => return unfit(format!("it has no variable {name}")),
            }
        }
        if self.wanted.is_empty() {
            let is_wanted = |i: &usize| {
                let v = &of.variables[*i];
                v.role == Role::Output && v.sort.is_number() && !v.is_list
            };
            wanted.extend((0..of.variables.len()).filter(is_wanted));
        }
        if count.saturating_mul(wanted.len() + 1) > MOST_NUMBERS {
            return unfit("that is too much to write down: take longer steps".into());
        }
        Ok(Plan {
            steps,
            tolerance,
            starts,
            inputs,
            wanted,
        })
    }
}

/// The value of `points` at `t`; there is at least one.
fn at(points: &[[f64; 2]], t: f64) -> f64 {
    let after = points.partition_point(|p| p[0] <= t);
    let before = after.checked_sub(1).map(|i| points[i]);
    match (before, points.get(after)) {
        (Some([t0, v0]), Some([t1, v1])) => v0 + (v1 - v0) * (t - t0) / (t1 - t0),
        (Some([_, v]), None) => v,
        (None, Some([_, v])) => *v,
        (None, None) => 0.0,
    }
}

/// Runs `member`, whose inputs and outputs are numbered by the places of the
/// variables and which has the values of the start already. `follow` hears the
/// part that is done and says whether to go on.
pub fn run(
    member: &mut dyn Member,
    plan: &Plan,
    names: Vec<String>,
    follow: &mut dyn FnMut(f64) -> bool,
) -> Result<Course, PackedError> {
    let mut out = Course {
        names,
        ..Course::default()
    };
    let Steps { start, stop, .. } = plan.steps;
    let mut each = |t: f64, all: &mut [&mut dyn Member]| -> Result<bool, PackedError> {
        let own = &mut all[0];
        let read = |place: &usize| own.get(*place);
        let row = plan.wanted.iter().map(read).collect::<Result<_, _>>()?;
        out.times.push(t);
        out.values.push(row);
        // For the step that begins now; after the last there is none.
        if t < stop {
            for (place, points) in &plan.inputs {
                own.set(*place, at(points, t), 0.0)?;
            }
        }
        Ok(follow((t - start) / (stop - start)))
    };
    let told = together::run(&mut [member], &[], Way::AtOnce, plan.steps, &mut each)?;
    out.ended = told.ended && told.time < stop;
    Ok(out)
}

#[cfg(test)]
#[path = "alone_tests.rs"]
mod tests;
