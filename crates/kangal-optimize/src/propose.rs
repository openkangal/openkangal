// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the next point promises most, read from the fitted surfaces.

use crate::bounds::Bounds;
use crate::front::hypervolume;
use crate::normal::{below, expected_gain};
use crate::place::{choice, chosen, distance2, held};
use crate::point::signed;
use crate::random::Random;
use crate::study::Study;
use crate::surface::{chance, Surface};

/// All that is known, as surfaces over the parts of the ranges.
pub(crate) struct Known<'a> {
    pub study: &'a Study,
    /// Points with values, and those that failed.
    pub good: &'a [Vec<f64>],
    pub failed: &'a [Vec<f64>],
    /// Points a limit of time or memory ended: only they themselves are not
    /// tried now.
    pub unfinished: &'a [Vec<f64>],
    /// Points being computed: a new one beside them would tell the same.
    pub open: &'a [Vec<f64>],
    pub bounds: Bounds,
    pub goals: Vec<Surface>,
    pub limits: Vec<Surface>,
    /// The costs of the good points that are allowed, in the surfaces' own
    /// scale.
    pub allowed: Vec<Vec<f64>>,
}

/// What to look for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Look<'a> {
    /// Anywhere a point may turn out better, or where little is known; `shy`:
    /// not on the refused side of the middle between a refusal and the good
    /// points.
    Wide { shy: bool },
    /// The least of goal `goal` by the surfaces, at most `reach` from `from`.
    Near {
        goal: usize,
        from: &'a [f64],
        reach: f64,
        /// By what a point promises, not by the surface alone.
        hope: bool,
    },
}

/// Candidates looked at, and how many of them are improved.
const CANDIDATES: usize = 1500;
const IMPROVED: usize = 6;
/// So many choices are tried one by one to improve a candidate; of more, those
/// the candidates drew.
const CHOICES: usize = 40;
/// A new point is at least this far from an unfinished one: beside it the
/// same would happen.
const ASIDE: f64 = 0.01;
/// Two points closer than this are one.
pub(crate) const SAME: f64 = 1e-4;

impl Known<'_> {
    /// How the cost of goal `n` lies at `p`: mean and spread.
    fn cost(&self, n: usize, p: &[f64]) -> (f64, f64) {
        let (mean, spread) = self.goals[n].at(p);
        (signed(self.study.goals[n].sense, mean), spread)
    }

    /// How far limit `n` is passed by the surface.
    fn passed(&self, n: usize, mean: f64) -> f64 {
        let limit = &self.study.limits[n];
        signed(limit.sense, mean - self.limits[n].inwards(limit.bound))
    }

    fn chance_allowed(&self, p: &[f64]) -> f64 {
        (0..self.limits.len())
            .map(|n| {
                let (mean, spread) = self.limits[n].at(p);
                below(-self.passed(n, mean) / spread.max(1e-9))
            })
            .product()
    }

    /// What a new point at `p` promises; larger is better.
    fn promise(&self, p: &[f64], corner: [f64; 2]) -> f64 {
        let may = self.chance_allowed(p) * chance(p, self.good, self.failed);
        if self.allowed.is_empty() {
            return may;
        }
        let gain = if self.goals.len() == 1 {
            let best = self
                .allowed
                .iter()
                .map(|c| c[0])
                .fold(f64::INFINITY, f64::min);
            let (mean, spread) = self.cost(0, p);
            expected_gain(best, mean, spread)
        } else {
            // The area a hopeful value of both goals would add.
            let hope = [0, 1].map(|n| {
                let (mean, spread) = self.cost(n, p);
                mean - spread
            });
            let mut all: Vec<[f64; 2]> = self.allowed.iter().map(|c| [c[0], c[1]]).collect();
            let before = hypervolume(&all, corner);
            all.push(hope);
            hypervolume(&all, corner) - before
        };
        gain * may
    }

    /// The least merit is wanted: the goal by its surface, with every limit
    /// passed far dearer than any gain.
    fn merit(&self, goal: usize, p: &[f64]) -> f64 {
        let cost = signed(self.study.goals[goal].sense, self.goals[goal].mean(p));
        let passed: f64 = (0..self.limits.len())
            .map(|n| self.passed(n, self.limits[n].mean(p)).max(0.0))
            .sum();
        cost + 100.0 * passed + 100.0 * (1.0 - chance(p, self.good, self.failed))
    }

    /// A place at most about `reach` from `from`; of choices the same one or,
    /// as often, any.
    fn around(&self, from: &[f64], reach: f64, random: &mut Random) -> Vec<f64> {
        let own = self.study.variables.iter().zip(from);
        own.map(|(v, f)| match v.choices() {
            None => f + reach * random.sway(),
            Some(count) => match random.below(2 * count) {
                n if n < count => choice(n),
                _ => *f,
            },
        })
        .collect()
    }

    /// How many choices of variable `d` are tried one by one.
    fn others(&self, d: usize) -> usize {
        let count = self.study.variables[d].choices();
        count.filter(|n| *n <= CHOICES).unwrap_or(0)
    }

    /// The best new point for `look`, and whether it is one: not too near a
    /// known point.
    pub fn best(&self, look: Look, random: &mut Random) -> Option<Vec<f64>> {
        let dims = self.study.variables.len();
        let corner = [0, 1].map(|n| {
            let all = self.allowed.iter().filter_map(|c| c.get(n));
            all.copied().fold(f64::NEG_INFINITY, f64::max) + 0.1
        });
        let apart = match look {
            Look::Wide { .. } => 0.05,
            Look::Near { reach, .. } => 0.3 * reach,
        };
        let beside = |p: &[f64]| {
            let is_within = |all: &[Vec<f64>], far: f64| {
                let mut all = all.iter();
                all.any(|q| distance2(p, q) < far * far)
            };
            is_within(self.open, apart) || is_within(self.unfinished, ASIDE)
        };
        let value = |p: &[f64]| match look {
            _ if self.bounds.exclude(p) || beside(p) => f64::INFINITY,
            Look::Wide { shy: true } if self.bounds.is_near(p, self.good) => f64::INFINITY,
            Look::Wide { .. } => -self.promise(p, corner),
            Look::Near { hope: true, .. } => -self.promise(p, corner),
            Look::Near { goal, .. } => self.merit(goal, p),
        };
        let within = |p: &[f64]| -> Vec<f64> {
            let inside: Vec<f64> = match look {
                Look::Wide { .. } => p.iter().map(|v| held(*v, 0.0, 1.0)).collect(),
                Look::Near { from, reach, .. } => p
                    .iter()
                    .zip(from)
                    .map(|(v, f)| {
                        // A point known from elsewhere may lie outside.
                        let f = held(*f, 0.0, 1.0);
                        held(*v, (f - reach).max(0.0), (f + reach).min(1.0))
                    })
                    .collect(),
            };
            self.study.snap(&inside)
        };
        let mut found: Vec<(f64, Vec<f64>)> = (0..CANDIDATES)
            .map(|n| {
                let wild: Vec<f64> = match look {
                    Look::Near { from, reach, .. } => self.around(from, reach, random),
                    // Some around the known points.
                    Look::Wide { .. } if n % 3 == 0 => {
                        let near = &self.good[random.below(self.good.len())];
                        self.around(near, 0.1, random)
                    }
                    Look::Wide { .. } => (0..dims).map(|_| random.part()).collect(),
                };
                let p = within(&wild);
                (value(&p), p)
            })
            .collect();
        if let Look::Near { from, .. } = look {
            found.push((value(from), from.to_vec()));
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.truncate(IMPROVED);
        let width = match look {
            Look::Wide { .. } => 0.1,
            Look::Near { reach, .. } => 0.3 * reach,
        };
        found.retain(|f| f.0.is_finite());
        for f in &mut found {
            *f = improve(&value, &within, &|d| self.others(d), f.clone(), width);
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let new = |p: &Vec<f64>| {
            let known = self.good.iter().chain(self.failed);
            known.map(|q| distance2(p, q)).fold(f64::INFINITY, f64::min) > SAME * SAME
        };
        // When looking near, a known point at the top means there is
        // nothing left to gain.
        match look {
            Look::Wide { .. } | Look::Near { hope: true, .. } => {
                found.into_iter().map(|f| f.1).find(new)
            }
            Look::Near { .. } => found.into_iter().map(|f| f.1).next().filter(new),
        }
    }
}

/// The most rounds along the axes. A few dozen do; a merit that gets better
/// by next to nothing could go on without end.
const ROUNDS: usize = 1000;

/// Steps along the axes that shrink when none helps. A variable of choices
/// takes each of its `choices` instead of a step.
fn improve(
    value: &impl Fn(&[f64]) -> f64,
    within: &impl Fn(&[f64]) -> Vec<f64>,
    choices: &impl Fn(usize) -> usize,
    (mut here, mut at): (f64, Vec<f64>),
    width: f64,
) -> (f64, Vec<f64>) {
    let mut step = width;
    for _ in 0..ROUNDS {
        if !(step > 1e-3 * width) {
            break;
        }
        let mut moved = false;
        for d in 0..at.len() {
            let is_choice = chosen(at[d]).is_some();
            let to: Vec<f64> = match is_choice {
                true => (0..choices(d)).map(choice).collect(),
                false => vec![at[d] + step, at[d] - step],
            };
            for to in to {
                let mut wild = at.clone();
                wild[d] = to;
                let there = within(&wild);
                let v = value(&there);
                if v < here {
                    (here, at, moved) = (v, there, true);
                    if !is_choice {
                        break;
                    }
                }
            }
        }
        if !moved {
            step *= 0.4;
        }
    }
    (here, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_steps_end_at_the_least_and_where_there_is_none() {
        let same = |p: &[f64]| p.to_vec();
        let bowl = |p: &[f64]| (p[0] - 0.3).powi(2);
        let (_, at) = improve(&bowl, &same, &|_| 0, (bowl(&[0.5]), vec![0.5]), 0.1);
        assert!((at[0] - 0.3).abs() < 1e-3, "{at:?}");
        // It falls for ever.
        let falls = |p: &[f64]| -p[0];
        let (_, at) = improve(&falls, &same, &|_| 0, (0.0, vec![0.0]), 0.1);
        assert!(at[0].is_finite() && at[0] > 1.0);
        // The best of four choices, whatever their order.
        let cost = |p: &[f64]| [3.0, 1.0, 0.0, 2.0][chosen(p[0]).unwrap()];
        let (_, at) = improve(&cost, &same, &|_| 4, (3.0, vec![choice(0)]), 0.1);
        assert_eq!(chosen(at[0]), Some(2));
    }
}
