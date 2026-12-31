// SPDX-License-Identifier: AGPL-3.0-or-later
//! What runs say of the inputs, and whether to believe it
//! (docs/design/parameter-study.md, "What matters").
//!
//! A curve is laid through the values of the runs. Each run is then foretold
//! from the others alone, without fitting again: the errors follow from the
//! matrix of the fit (Dubrule 1983 for the smooth one; the same with least
//! squares). Only what foretells the runs may say which input matters.

mod best;
pub(crate) mod columns;
mod shares;

pub use shares::{shares, Shares};

use crate::random::Random;
use crate::study::Variable;
use crate::surface::{Column, Surface};
use columns::{dot, Span};

/// What is laid through the values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    /// A smooth surface through every value, as the goal search takes it.
    #[default]
    Smooth,
    /// A plane: each input by itself, evenly.
    Straight,
    /// A square law: squares of the inputs and their products too.
    Square,
}

/// Why the runs say nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoTrust {
    NoInput,
    /// So many runs are needed.
    TooFew {
        needed: usize,
    },
    /// The value is the same in all runs.
    Constant,
    /// This input has the same value in all runs.
    Unchanged(usize),
    /// These inputs changed together: nobody can tell which of them it was.
    Together(Vec<usize>),
    /// Terms of the fit cannot be told apart with these runs.
    Unclear,
    /// Some run alone decides a term of the fit, so that it cannot be
    /// foretold without itself.
    Alone,
}

/// How far to believe a fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Nine tenths of the change are foretold.
    Good,
    /// Seven tenths.
    Rough,
    No,
}

/// What the parts of the change that are foretold must be.
const GOOD: f64 = 0.9;
const ROUGH: f64 = 0.7;
/// So much of an input must not follow from the others.
const APART: f64 = 0.1;
/// A product of two inputs that follows from each of them by itself.
const UNSEEN: f64 = 1e-6;
/// The least of a pivot when runs are left out.
const LEAST: f64 = 1e-9;

#[derive(Clone, Debug)]
enum Model {
    Smooth(Box<Surface>),
    /// The weights of the terms.
    Sum(Fit, Vec<f64>),
}

/// A fit with the errors it makes at runs it has not seen.
#[derive(Clone, Debug)]
pub struct Trust {
    variables: Vec<Variable>,
    model: Model,
    foretold: Vec<f64>,
    explained: f64,
    error: f64,
    unseen: Vec<[usize; 2]>,
}

/// The terms of input `v` alone at part `p` of its range, straight.
fn terms(v: &Variable, p: f64) -> Vec<f64> {
    match v.choices() {
        // The first choice is what the others are held against.
        Some(count) => {
            let own = crate::place::chosen(p);
            (1..count).map(|c| f64::from(own == Some(c))).collect()
        }
        None => vec![p - 0.5],
    }
}

/// The terms of a fit at `parts`: 1, each input, and of a square law their
/// squares and products.
fn row(variables: &[Variable], fit: Fit, parts: &[f64]) -> Vec<f64> {
    let own: Vec<Vec<f64>> = (variables.iter().zip(parts))
        .map(|(v, p)| terms(v, *p))
        .collect();
    let mut out = vec![1.0];
    out.extend(own.iter().flatten());
    if fit == Fit::Square {
        for (i, a) in own.iter().enumerate() {
            if variables[i].choices().is_none() {
                out.push(a[0] * a[0]);
            }
            for b in &own[..i] {
                out.extend(b.iter().flat_map(|b| a.iter().map(move |a| a * b)));
            }
        }
    }
    out
}

/// Rows as columns.
fn turned(rows: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let count = rows.first().map_or(0, Vec::len);
    (0..count)
        .map(|c| rows.iter().map(|r| r[c]).collect())
        .collect()
}

/// The columns of input `i` alone, without their mean.
fn columns_of(v: &Variable, parts: &[Vec<f64>], i: usize) -> Vec<Vec<f64>> {
    let rows: Vec<Vec<f64>> = parts.iter().map(|p| terms(v, p[i])).collect();
    let mut out = turned(&rows);
    for c in &mut out {
        let mean = c.iter().sum::<f64>() / c.len() as f64;
        c.iter_mut().for_each(|v| *v -= mean);
    }
    out
}

/// The inputs that mostly follow from the others in these runs.
fn together(own: &[Vec<Vec<f64>>]) -> Vec<usize> {
    let follows = |i: &usize| {
        let others: Vec<Vec<f64>> = (own.iter().enumerate())
            .filter(|(n, _)| n != i)
            .flat_map(|(_, c)| c.iter().cloned())
            .collect();
        let span = Span::of(&others);
        own[*i].iter().any(|c| span.beside(c) < APART)
    };
    (0..own.len()).filter(follows).collect()
}

fn times(a: &[f64], b: &[f64]) -> Vec<f64> {
    a.iter().zip(b).map(|(a, b)| a * b).collect()
}

/// The pairs whose joint effect no run shows: they never changed both at
/// once, or always in step.
fn unseen(variables: &[Variable], own: &[Vec<Vec<f64>>]) -> Vec<[usize; 2]> {
    let mut out = Vec::new();
    for j in 0..own.len() {
        for i in 0..j {
            let mut alone = vec![vec![1.0; own[i].first().map_or(0, Vec::len)]];
            for n in [i, j] {
                alone.extend(own[n].iter().cloned());
                if variables[n].choices().is_none() {
                    alone.push(times(&own[n][0], &own[n][0]));
                }
            }
            let span = Span::of(&alone);
            let mut products = own[i]
                .iter()
                .flat_map(|a| own[j].iter().map(move |b| times(a, b)));
            if products.all(|p| span.beside(&p) < UNSEEN) {
                out.push([i, j]);
            }
        }
    }
    out
}

/// The errors of runs foretold without themselves, `out` left out at once:
/// with `q` the matrix that turns the values into the errors of the fit, those
/// of a group solve its block of `q` for the same rows of `q` times `values`.
fn errors(q: &[f64], values: &[f64], out: usize) -> Option<Vec<f64>> {
    let n = values.len();
    let left: Vec<f64> = (0..n)
        .map(|r| dot(&q[r * n..(r + 1) * n], values))
        .collect();
    let mut order: Vec<usize> = (0..n).collect();
    if out > 1 {
        // Neighbours in the table are alike: leave out others.
        let mut random = Random::new(1);
        for k in (1..n).rev() {
            order.swap(k, random.below(k + 1));
        }
    }
    let mut all = vec![0.0; n];
    for group in order.chunks(out.max(1)) {
        let m = group.len();
        let mut l = vec![0.0; m * m];
        for r in 0..m {
            for c in 0..=r {
                let known: f64 = (0..c).map(|k| l[r * m + k] * l[c * m + k]).sum();
                let v = q[group[r] * n + group[c]] - known;
                if r == c {
                    if !(v > LEAST) {
                        return None;
                    }
                    l[r * m + r] = v.sqrt();
                } else {
                    l[r * m + c] = v / l[c * m + c];
                }
            }
        }
        let mut b: Vec<f64> = group.iter().map(|g| left[*g]).collect();
        for r in 0..m {
            let known: f64 = (0..r).map(|c| l[r * m + c] * b[c]).sum();
            b[r] = (b[r] - known) / l[r * m + r];
        }
        for r in (0..m).rev() {
            let known: f64 = (r + 1..m).map(|c| l[c * m + r] * b[c]).sum();
            b[r] = (b[r] - known) / l[r * m + r];
        }
        for (g, e) in group.iter().zip(b) {
            all[*g] = e;
        }
    }
    Some(all)
}

/// The fit of the values and what it foretells of each run without it.
fn fitted(
    variables: &[Variable],
    parts: &[Vec<f64>],
    values: &[f64],
    fit: Fit,
    out: usize,
) -> Result<(Model, Vec<f64>), NoTrust> {
    let n = values.len();
    if fit == Fit::Smooth {
        let column = Column {
            values,
            slopes: &[],
        };
        let surface = Surface::new(parts, column, None);
        let own: Vec<f64> = values.iter().map(|v| surface.inwards(*v)).collect();
        let errors = errors(&surface.leaving(), &own, out).ok_or(NoTrust::Alone)?;
        let both = own.iter().zip(&errors);
        let foretold = both.map(|(v, e)| surface.outwards(v - e)).collect();
        return Ok((Model::Smooth(Box::new(surface)), foretold));
    }
    let rows: Vec<Vec<f64>> = parts.iter().map(|p| row(variables, fit, p)).collect();
    let mut span = Span::default();
    if !turned(&rows).iter().all(|c| span.add(c)) {
        return Err(NoTrust::Unclear);
    }
    let mut q = vec![0.0; n * n];
    for r in 0..n {
        for c in 0..n {
            let seen: f64 = span.across.iter().map(|a| a[r] * a[c]).sum();
            q[r * n + c] = f64::from(r == c) - seen;
        }
    }
    let errors = errors(&q, values, out).ok_or(NoTrust::Alone)?;
    let foretold = values.iter().zip(&errors).map(|(v, e)| v - e).collect();
    Ok((Model::Sum(fit, span.weights(values)), foretold))
}

/// The fewest runs a fit needs beside those left out.
pub fn runs_needed(variables: &[Variable], fit: Fit, out: usize) -> usize {
    let least = match fit {
        Fit::Smooth => crate::search::least_points(variables.len()),
        fit => {
            let low = |v: &Variable| v.choices().map_or(0.0, |_| crate::place::choice(0));
            let any: Vec<f64> = variables.iter().map(low).collect();
            row(variables, fit, &any).len()
        }
    };
    least + out.max(1)
}

impl Trust {
    /// Fits the `values` of the runs at the places `at` (a value of each of
    /// `variables`), and foretells the runs with `out` of them left out at a
    /// time.
    pub fn of(
        variables: &[Variable],
        at: &[Vec<f64>],
        values: &[f64],
        fit: Fit,
        out: usize,
    ) -> Result<Trust, NoTrust> {
        if variables.is_empty() {
            return Err(NoTrust::NoInput);
        }
        let n = values.len();
        let needed = runs_needed(variables, fit, out);
        if n < needed {
            return Err(NoTrust::TooFew { needed });
        }
        let mean = values.iter().sum::<f64>() / n as f64;
        let whole: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
        if !(whole > 1e-24 * mean * mean * n as f64) {
            return Err(NoTrust::Constant);
        }
        for i in 0..variables.len() {
            if at.iter().all(|p| p[i] == at[0][i]) {
                return Err(NoTrust::Unchanged(i));
            }
        }
        let parts: Vec<Vec<f64>> = at.iter().map(|p| places(variables, p)).collect();
        let own: Vec<Vec<Vec<f64>>> = (variables.iter().enumerate())
            .map(|(i, v)| columns_of(v, &parts, i))
            .collect();
        let bound = together(&own);
        if !bound.is_empty() {
            return Err(NoTrust::Together(bound));
        }
        let (model, foretold) = fitted(variables, &parts, values, fit, out)?;
        let off: f64 = (values.iter().zip(&foretold))
            .map(|(v, f)| (v - f).powi(2))
            .sum();
        Ok(Trust {
            variables: variables.to_vec(),
            model,
            foretold,
            explained: 1.0 - off / whole,
            error: (off / n as f64).sqrt(),
            unseen: unseen(variables, &own),
        })
    }

    /// Each run as the others foretell it.
    pub fn foretold(&self) -> &[f64] {
        &self.foretold
    }

    /// How much of the change of the value is foretold; 1: all of it, 0 or
    /// less: no more than their mean does.
    pub fn explained(&self) -> f64 {
        self.explained
    }

    /// How far a foretold run is off, as the root of the mean square.
    pub fn error(&self) -> f64 {
        self.error
    }

    pub fn level(&self) -> Level {
        match self.explained {
            e if e >= GOOD => Level::Good,
            e if e >= ROUGH => Level::Rough,
            _ => Level::No,
        }
    }

    /// Pairs of inputs whose joint effect the runs cannot show.
    pub fn unseen(&self) -> &[[usize; 2]] {
        &self.unseen
    }

    /// Does `at` lie within what was computed? Beyond it a fit says little.
    pub fn is_within(&self, at: &[f64]) -> bool {
        let mut both = self.variables.iter().zip(at);
        both.all(|(v, a)| match v.choices() {
            Some(count) => (0.0..count as f64).contains(a),
            None => (v.low..=v.high).contains(a),
        })
    }

    fn value_of(&self, parts: &[f64]) -> f64 {
        match &self.model {
            Model::Smooth(s) => s.value(parts),
            Model::Sum(fit, weights) => dot(&row(&self.variables, *fit, parts), weights),
        }
    }

    /// The fitted value at `at`.
    pub fn value(&self, at: &[f64]) -> f64 {
        self.value_of(&places(&self.variables, at))
    }

    /// The fitted value over input `variable`, the others as in `at`: pairs
    /// of the input and the value. A choice has one for each.
    pub fn course(&self, at: &[f64], variable: usize, steps: usize) -> Vec<[f64; 2]> {
        let Some(v) = self.variables.get(variable) else {
            return Vec::new();
        };
        let mut at = at.to_vec();
        let steps = match v.choices() {
            Some(count) => count - 1,
            None => steps.max(1),
        };
        (0..=steps)
            .map(|n| {
                at[variable] = match v.choices() {
                    Some(_) => n as f64,
                    None => v.low + (v.high - v.low) * n as f64 / steps as f64,
                };
                [at[variable], self.value(&at)]
            })
            .collect()
    }

    /// How much of the change each input causes over its whole range.
    pub fn shares(&self) -> Shares {
        let f = |drawn: &[f64]| {
            let own = self.variables.iter().zip(drawn);
            let parts: Vec<f64> = own.map(|(v, p)| v.part(v.at(*p))).collect();
            self.value_of(&parts)
        };
        shares(&f, self.variables.len(), 1)
    }
}

/// The values `at` as parts of the ranges.
fn places(variables: &[Variable], at: &[f64]) -> Vec<f64> {
    variables.iter().zip(at).map(|(v, a)| v.part(*a)).collect()
}

#[cfg(test)]
mod tests;
