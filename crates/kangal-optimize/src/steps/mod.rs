// SPDX-License-Identifier: AGPL-3.0-or-later
//! Going from the design as it is, step by step, along its slopes
//! (docs/design/goal-search.md, "Steps"). Where a surface looks over whole
//! ranges, this only goes downhill: few points however many variables there
//! are, and the nearest good design, not the best of all.
//!
//! A step is the best place of a simple model of the goal and the limits
//! ([`model`]) within a box around the best point so far. It counts only when
//! what was computed there is truly better: allowed, and the goal less; while
//! no point is allowed, the limits passed by less. Else the box shrinks and the
//! model learns from the miss. All of it follows from the points told, so a
//! search that was stopped goes on where it was.

mod model;

use crate::place::{distance2, distance_max, held};
use crate::point::{signed, Values};
use crate::propose::SAME;
use crate::search::Search;
use model::{best, Around, Model, Seen};

/// The box at first, at most and at least, as parts of the ranges.
const BOX: [f64; 3] = [0.2, 0.5, 2e-3];
/// After a step to its edge that was better, and after a miss, as a part of
/// the way of the miss.
const WIDER: f64 = 1.6;
const NARROWER: f64 = 0.5;
/// Less than this part of the goal is no gain: neither to go for nor to keep.
const TRULY: f64 = 1e-4;

pub(crate) enum Step {
    To(Vec<f64>),
    /// Nothing better is in reach.
    Done,
    /// There are no slopes to go by, or they mislead.
    Lost,
}

/// Goal and limits of a point, each with its slopes when it has some.
type Told = Vec<(f64, Option<Vec<f64>>)>;

/// Where the steps stand.
struct Stand {
    /// The best point, by its place among all.
    at: usize,
    /// The one before it.
    before: Option<usize>,
    /// Those tried from it since.
    missed: Vec<usize>,
    size: f64,
}

impl Search {
    /// Is point `n` truly better than point `than`?
    fn is_better(&self, n: usize, than: usize) -> bool {
        let of = |n: usize| {
            let p = &self.points[n];
            let own = match p.allowed {
                true => p.costs(&self.study).map(|c| c[0]),
                false => p.passed(&self.study),
            };
            own.map(|v| (p.allowed, v))
        };
        match (of(n), of(than)) {
            (Some(_), None) => true,
            (Some((new, a)), Some((old, b))) if new == old => a < b - TRULY * b.abs(),
            (Some((new, _)), Some(_)) => new,
            (None, _) => false,
        }
    }

    fn stand(&self) -> Option<Stand> {
        let is_usable = |n: &usize| self.points[*n].values().is_some();
        let first = (0..self.points.len()).find(is_usable)?;
        let mut own = Stand {
            at: first,
            before: None,
            missed: Vec::new(),
            size: BOX[0],
        };
        for n in first + 1..self.points.len() {
            let way = distance_max(&self.parts[n], &self.parts[own.at]);
            if self.is_better(n, own.at) {
                if way > 0.9 * own.size {
                    own.size = (WIDER * own.size).min(BOX[1]);
                }
                (own.before, own.at) = (Some(own.at), n);
                own.missed.clear();
            } else if way <= 1.01 * own.size {
                own.size = NARROWER * way;
                own.missed.push(n);
            }
        }
        Some(own)
    }

    /// The goal, less being better, and then each limit, kept at 0 or below,
    /// as a value and slopes over the whole ranges.
    fn told(&self, v: &Values) -> Told {
        let goal = (0.0, 1.0, self.study.goals[0].sense);
        let limits = self.study.limits.iter();
        let limits = limits.map(|l| (l.bound, l.bound.abs().max(1e-300), l.sense));
        let values = v.goals.iter().chain(&v.limits).enumerate();
        let both = values.zip(std::iter::once(goal).chain(limits));
        both.map(|((n, v_n), (bound, size, sense))| {
            let slopes = v.slopes.get(n).and_then(Option::as_ref).map(|own| {
                let all = own.iter().zip(&self.study.variables);
                all.map(|(s, v)| match v.choices() {
                    Some(_) => 0.0,
                    None => signed(sense, s * (v.high - v.low)) / size,
                })
                .collect()
            });
            (signed(sense, v_n - bound) / size, slopes)
        })
        .collect()
    }

    pub(crate) fn step(&self) -> Step {
        let Some(mut stand) = self.stand() else {
            return Step::Lost;
        };
        // Slopes that led to something better are not all wrong.
        if stand.before.is_none() && self.foretold().iter().any(|f| !f.helps()) {
            return Step::Lost;
        }
        let at = &self.parts[stand.at];
        let variables = &self.study.variables;
        // A choice stays; it stands at a place of its own.
        let zero: Vec<Option<f64>> = (variables.iter())
            .map(|v| (v.choices().is_none() && v.low >= 0.0).then(|| v.part(0.0)))
            .collect();
        let around = Around { at, zero: &zero };
        let of = |n: usize| self.points[n].values().map(|v| self.told(v));
        let Some(own) = of(stand.at) else {
            return Step::Lost;
        };
        let mut models = Vec::with_capacity(own.len());
        for (value, slopes) in &own {
            let Some(slopes) = slopes else {
                return Step::Lost;
            };
            models.push(Model::new(around, *value, slopes));
        }
        // The one told last says most of how the slopes turn.
        let others = stand.before.iter().chain(&stand.missed).rev();
        let others: Vec<(usize, Told)> = others.filter_map(|n| Some((*n, of(*n)?))).collect();
        for (j, model) in models.iter_mut().enumerate() {
            let mut all = others.iter().map(|(n, told)| Seen {
                at: &self.parts[*n],
                value: told[j].0,
                slopes: told[j].1.as_deref(),
            });
            if let Some(last) = all.next() {
                model.bend(around, &last);
                model.raise(around, &last);
            }
            all.for_each(|s| model.raise(around, &s));
        }
        let allowed = self.points[stand.at].allowed;
        while stand.size >= BOX[2] {
            let end =
                |way: f64| -> Vec<f64> { at.iter().map(|p| held(p + way, 0.0, 1.0)).collect() };
            let place = best(
                around,
                &models[0],
                &models[1..],
                &end(-stand.size),
                &end(stand.size),
            );
            let hoped = models[0].at(around, &place);
            if allowed && hoped > own[0].0 - TRULY * own[0].0.abs() {
                return Step::Done;
            }
            let place = self.study.snap(&place);
            let is_known = |q: &Vec<f64>| distance2(&place, q) <= SAME * SAME;
            if !self.parts.iter().any(is_known) {
                return Step::To(place);
            }
            stand.size *= NARROWER;
        }
        Step::Done
    }
}
