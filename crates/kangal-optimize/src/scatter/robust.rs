// SPDX-License-Identifier: AGPL-3.0-or-later
//! The best design that stays good when its inputs scatter (Beyer and
//! Sendhoff 2007): not the one with the best value, but the one whose mean
//! with some spreads to the bad side is best, while no more parts than allowed
//! break a limit. Read from fits; the design found is to be computed.

use super::{all_usable, Law, NoShare};
use crate::moments::Moments;
use crate::point::signed;
use crate::random::Random;
use crate::sampling::latin;
use crate::study::{Limit, Sense, Variable};
use crate::trust::{Level, Trust};

/// Parts drawn for each design that is looked at. All designs have the same
/// draws, so that two are not told apart by chance.
const PARTS: usize = 400;
/// So much of them may lie outside the runs of the fits.
const OUTSIDE: f64 = 0.01;
/// Designs of the first look for each input, and at the most.
const LOOKED: usize = 64;
const MOST_LOOKED: usize = 512;
/// The best of them from which the search goes on.
const STARTS: usize = 4;
/// Its first and its last steps, as parts of the ranges.
const STEPS: [f64; 2] = [0.1, 1e-3];
const ROUNDS: usize = 200;

/// What is looked for.
pub struct Wanted<'a> {
    pub goal: &'a Trust,
    pub sense: Sense,
    pub limits: &'a [(&'a Trust, &'a Limit)],
    /// Can there be such a design? Relations between the inputs are asked
    /// here.
    pub allowed: &'a dyn Fn(&[f64]) -> bool,
    /// So many spreads count beside the mean.
    pub spreads: f64,
    /// The share of parts that may break a limit, 0 to 1.
    pub failing: f64,
    pub seed: u64,
}

/// A design and what its parts give.
#[derive(Clone, Debug, PartialEq)]
pub struct Judged {
    pub at: Vec<f64>,
    /// The value without scatter.
    pub value: f64,
    pub mean: f64,
    pub spread: f64,
    /// The share of parts that break a limit.
    pub failing: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Robust {
    pub design: Judged,
    /// The best one if nothing scattered; none: no design keeps the limits.
    pub plain: Option<Judged>,
}

/// How far a design is over what may fail, and its cost: less is better.
type Cost = [f64; 2];

fn is_less(a: &Cost, b: &Cost) -> bool {
    a[0] < b[0] || (a[0] == b[0] && a[1] < b[1])
}

struct Look<'a> {
    variables: &'a [Variable],
    laws: &'a dyn Fn(&[f64]) -> Vec<Law>,
    wanted: &'a Wanted<'a>,
    /// Numbers of the normal distribution for each part.
    drawn: Vec<Vec<f64>>,
}

impl Look<'_> {
    fn at(&self, parts: &[f64]) -> Vec<f64> {
        let both = self.variables.iter().zip(parts);
        both.map(|(v, p)| v.at(*p)).collect()
    }

    fn breaks(&self, at: &[f64]) -> bool {
        let limits = self.wanted.limits.iter();
        limits.into_iter().any(|(f, l)| !l.holds(f.value(at)))
    }

    /// The design at `at` with its scatter; else how much of its parts lie
    /// outside the runs.
    fn judged(&self, at: &[f64]) -> Result<Judged, f64> {
        let laws = (self.laws)(at);
        let sound = laws.iter().all(Law::is_usable);
        let part =
            |z: &Vec<f64>| -> Vec<f64> { laws.iter().zip(z).map(|(l, z)| l.at(*z)).collect() };
        let goal = self.wanted.goal;
        let mut seen = Moments::default();
        let (mut outside, mut failed) = (0usize, 0usize);
        for z in self.drawn.iter().filter(|_| sound) {
            let own = part(z);
            if !goal.is_within(&own) {
                outside += 1;
                continue;
            }
            seen.take(goal.value(&own));
            failed += usize::from(self.breaks(&own));
        }
        let count = self.drawn.len() as f64;
        let outside = if sound { outside as f64 / count } else { 1.0 };
        if outside > OUTSIDE {
            return Err(outside);
        }
        Ok(Judged {
            at: at.to_vec(),
            value: goal.value(at),
            mean: seen.mean(),
            spread: seen.spread(),
            failing: failed as f64 / seen.count().max(1) as f64,
        })
    }

    fn cost(&self, j: &Judged) -> Cost {
        let w = self.wanted;
        let over = (j.failing - w.failing).max(0.0);
        [over, signed(w.sense, j.mean) + w.spreads * j.spread]
    }

    /// The parts of the ranges with the least `cost`.
    fn least(&self, cost: &dyn Fn(&[f64]) -> Option<Cost>) -> Option<(Vec<f64>, Cost)> {
        let dims = self.variables.len();
        let count = (LOOKED * dims).min(MOST_LOOKED);
        let mut random = Random::new(self.wanted.seed);
        let mut all: Vec<(Vec<f64>, Cost)> = latin(count, dims, &mut random)
            .into_iter()
            .filter_map(|p| Some((p.clone(), cost(&self.at(&p))?)))
            .collect();
        all.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]).then(a.1[1].total_cmp(&b.1[1])));
        all.truncate(STARTS);
        let mut best: Option<(Vec<f64>, Cost)> = None;
        for (mut here, mut least) in all {
            let mut step = STEPS[0];
            for _ in 0..ROUNDS {
                if step < STEPS[1] {
                    break;
                }
                let mut is_moved = false;
                for (d, v) in self.variables.iter().enumerate() {
                    // Less would be the same value again.
                    let own = match (v.choices(), v.step) {
                        (Some(count), _) => 1.0 / count as f64,
                        (None, Some(s)) => s / (v.high - v.low),
                        (None, None) => 0.0,
                    };
                    for by in [step.max(own), -step.max(own)] {
                        let mut there = here.clone();
                        there[d] = (there[d] + by).clamp(0.0, 1.0);
                        let Some(c) = cost(&self.at(&there)) else {
                            continue;
                        };
                        if is_less(&c, &least) {
                            (here, least, is_moved) = (there, c, true);
                        }
                    }
                }
                if !is_moved {
                    step *= 0.5;
                }
            }
            if best.as_ref().is_none_or(|b| is_less(&least, &b.1)) {
                best = Some((here, least));
            }
        }
        best
    }
}

/// Looks for the design that stays good over the ranges of `variables`; `laws`
/// says how the inputs of the design at some values scatter.
pub fn stays_good(
    variables: &[Variable],
    laws: &dyn Fn(&[f64]) -> Vec<Law>,
    wanted: &Wanted,
) -> Result<Robust, NoShare> {
    let fits = std::iter::once(wanted.goal).chain(wanted.limits.iter().map(|l| l.0));
    if let Some(n) = fits.into_iter().position(|f| f.level() == Level::No) {
        return Err(NoShare::BadFit(n));
    }
    let middle: Vec<f64> = variables.iter().map(|v| v.at(0.5)).collect();
    all_usable(&laws(&middle))?;
    let mut random = Random::new(wanted.seed);
    let one = |_| variables.iter().map(|_| random.normal()).collect();
    let look = Look {
        variables,
        laws,
        wanted,
        drawn: (0..PARTS).map(one).collect(),
    };
    let outside = std::cell::Cell::new(1.0f64);
    let judged = |at: &[f64]| {
        if !(wanted.allowed)(at) {
            return None;
        }
        match look.judged(at) {
            Ok(j) => Some(look.cost(&j)),
            Err(part) => {
                outside.set(outside.get().min(part));
                None
            }
        }
    };
    let (best, cost) = look.least(&judged).ok_or(NoShare::Outside(outside.get()))?;
    let is_plain = |at: &[f64]| {
        let kept = (wanted.allowed)(at) && !look.breaks(at);
        kept.then(|| [0.0, signed(wanted.sense, wanted.goal.value(at))])
    };
    let plain = look.least(&is_plain).map(|(p, _)| look.at(&p));
    let gone = NoShare::Outside(outside.get());
    let design = look.judged(&look.at(&best)).map_err(|_| gone)?;
    if cost[0] > 0.0 {
        return Err(NoShare::NoneHolds(design.failing));
    }
    Ok(Robust {
        design,
        plain: plain.and_then(|at| look.judged(&at).ok()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trust::Fit;

    fn over(from: f64, to: f64, steps: usize, law: impl Fn(f64) -> f64) -> (Variable, Trust) {
        let v = Variable::new("x", from, to);
        let at: Vec<Vec<f64>> = (0..=steps)
            .map(|n| vec![from + (to - from) * n as f64 / steps as f64])
            .collect();
        let values: Vec<f64> = at.iter().map(|p| law(p[0])).collect();
        let trust = Trust::of(std::slice::from_ref(&v), &at, &values, Fit::Smooth, 1).unwrap();
        (v, trust)
    }

    fn scattered(spread: f64) -> impl Fn(&[f64]) -> Vec<Law> {
        move |at| {
            let mean = at[0];
            vec![Law::Normal { mean, spread }]
        }
    }

    /// A narrow high hill and a wide lower one. A hill `a exp(-(x-c)²/2w²)`
    /// has with a normal scatter `s` at its top the mean `a w / √(w² + s²)`.
    #[test]
    fn of_two_hills_the_wide_one_stays_good() {
        let hill = |x: f64, a: f64, c: f64, w: f64| a * (-0.5 * ((x - c) / w).powi(2)).exp();
        let law = |x| hill(x, 10.0, 2.5, 0.5) + hill(x, 7.0, 7.0, 1.5);
        let (v, trust) = over(0.0, 10.0, 40, law);
        let wanted = Wanted {
            goal: &trust,
            sense: Sense::Most,
            limits: &[],
            allowed: &|_| true,
            spreads: 1.0,
            failing: 0.0,
            seed: 1,
        };
        let own = stays_good(&[v], &scattered(0.8), &wanted).unwrap();
        assert!((own.design.at[0] - 7.0).abs() < 0.4, "{own:?}");
        let mean = 7.0 * 1.5 / (1.5f64 * 1.5 + 0.8 * 0.8).sqrt();
        assert!((own.design.mean - mean).abs() < 0.2, "{own:?}");
        let plain = own.plain.unwrap();
        assert!((plain.at[0] - 2.5).abs() < 0.1, "{plain:?}");
        assert!(plain.spread > own.design.spread);
    }

    /// The least x with x at least 5 in all but 2.275 % of the parts lies two
    /// spreads above it.
    #[test]
    fn a_limit_is_kept_with_room_for_the_scatter() {
        let (v, trust) = over(0.0, 10.0, 10, |x| x);
        let limit = Limit::at_least("x", 5.0);
        let limits = [(&trust, &limit)];
        let wanted = Wanted {
            goal: &trust,
            sense: Sense::Least,
            limits: &limits,
            allowed: &|_| true,
            spreads: 0.0,
            failing: 0.02275,
            seed: 3,
        };
        let own = stays_good(&[v.clone()], &scattered(0.5), &wanted).unwrap();
        // Of 400 parts the share is known within 0.75 %: a quarter spread.
        assert!((own.design.at[0] - 6.0).abs() < 0.2, "{own:?}");
        assert!((own.plain.unwrap().at[0] - 5.0).abs() < 0.02);
        // So wide a scatter leaves the runs everywhere.
        let none = stays_good(&[v], &scattered(9.0), &wanted);
        assert!(matches!(none, Err(NoShare::Outside(_))), "{none:?}");
    }
}
