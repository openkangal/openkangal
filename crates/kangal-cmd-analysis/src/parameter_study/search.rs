// SPDX-License-Identifier: AGPL-3.0-or-later
//! The value of a parameter at which a result reaches a limit
//! (docs/design/parameter-study.md, "Find the value"): the two ends of the
//! range are computed, then designs between the last one that keeps the limit
//! and the last one that does not.

use super::Bench;
use crate::analysis::{DesignOutcome, Goal};
use crate::params::ParamKind;
use crate::progress;

/// The most designs computed for one search.
const MOST: usize = 14;
/// Near enough: this part of the limit.
const NEAR: f64 = 0.005;
/// Or the values between which it lies are this part of the range apart.
const CLOSE: f64 = 0.002;
/// The ends are alike: so many designs between them are looked at.
const LOOKED: usize = 4;

/// A design that was computed: the value of the parameter and of the result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tried {
    pub(crate) value: f64,
    pub(crate) result: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Found {
    /// The last design that keeps the limit, and the next one that does
    /// not.
    Between {
        keeps: Tried,
        breaks: Tried,
    },
    /// Every design tried keeps the limit, or none does; the one nearest
    /// to it.
    Never {
        all_keep: bool,
        nearest: Tried,
    },
    /// A design that is needed failed: its value, and why.
    Failed {
        value: f64,
        why: String,
    },
    /// It gives no such result.
    NoResult,
    Stopped,
}

struct Search<'g> {
    goal: &'g Goal,
    kind: ParamKind,
    tried: Vec<Tried>,
    /// Computes the design with a value of the parameter.
    solve: &'g mut dyn FnMut(usize, f64) -> Result<f64, Found>,
}

impl Search<'_> {
    fn at(&mut self, value: f64) -> Result<Tried, Found> {
        let value = match self.kind {
            ParamKind::Integer => value.round(),
            _ => value,
        };
        if let Some(known) = self.tried.iter().find(|t| t.value == value) {
            return Ok(*known);
        }
        let result = (self.solve)(self.tried.len(), value)?;
        let tried = Tried { value, result };
        self.tried.push(tried);
        Ok(tried)
    }

    /// Two neighbours of which only one keeps the limit.
    fn change(&self) -> Option<(Tried, Tried)> {
        let mut all = self.tried.clone();
        all.sort_by(|a, b| a.value.total_cmp(&b.value));
        let kept = |t: &Tried| self.goal.is_kept(t.result);
        let pair = all.windows(2).find(|w| kept(&w[0]) != kept(&w[1]))?;
        Some(match kept(&pair[0]) {
            true => (pair[0], pair[1]),
            false => (pair[1], pair[0]),
        })
    }

    fn run(&mut self, [from, to]: [f64; 2]) -> Result<Found, Found> {
        self.at(from)?;
        self.at(to)?;
        for i in 1..=LOOKED {
            if self.change().is_some() {
                break;
            }
            self.at(from + (to - from) * i as f64 / (LOOKED + 1) as f64)?;
        }
        let Some((mut keeps_it, mut breaks_it)) = self.change() else {
            return Ok(self.never());
        };
        while self.tried.len() < MOST {
            let apart = (keeps_it.value - breaks_it.value).abs();
            let near = (keeps_it.result - self.goal.limit).abs() <= NEAR * self.goal.limit.abs();
            let whole = self.kind == ParamKind::Integer && apart <= 1.0;
            if near || whole || apart <= CLOSE * (to - from).abs() {
                break;
            }
            let before = self.tried.len();
            let next = self.at(self.between(keeps_it, breaks_it))?;
            if self.tried.len() == before {
                break;
            }
            match self.goal.is_kept(next.result) {
                true => keeps_it = next,
                false => breaks_it = next,
            }
        }
        Ok(Found::Between {
            keeps: keeps_it,
            breaks: breaks_it,
        })
    }

    /// Where the curve through both comes to the limit, a little on the side
    /// that keeps it, so that a good guess ends the search; never next to
    /// one of them.
    fn between(&self, keeps_it: Tried, breaks_it: Tried) -> f64 {
        let limit = self.goal.limit;
        let inside = match self.goal.is_least() {
            true => limit + 0.5 * NEAR * limit.abs(),
            false => limit - 0.5 * NEAR * limit.abs(),
        };
        let ends = [keeps_it.value, breaks_it.value];
        let value = crossing(ends, [keeps_it.result, breaks_it.result], inside);
        let part = (value - ends[0]) / (ends[1] - ends[0]);
        let part = if part.is_finite() { part } else { 0.5 };
        let value = ends[0] + (ends[1] - ends[0]) * part.clamp(0.05, 0.9);
        if self.kind != ParamKind::Integer {
            return value;
        }
        let (lo, hi) = (
            keeps_it.value.min(breaks_it.value) + 1.0,
            keeps_it.value.max(breaks_it.value) - 1.0,
        );
        value.round().clamp(lo, hi.max(lo))
    }

    fn never(&self) -> Found {
        let off = |t: &Tried| (t.result - self.goal.limit).abs();
        let nearest = self.tried.iter().min_by(|a, b| off(a).total_cmp(&off(b)));
        match nearest {
            Some(t) => Found::Never {
                all_keep: self.goal.is_kept(t.result),
                nearest: *t,
            },
            None => Found::NoResult,
        }
    }
}

/// Where a curve through two points reaches `level`: a power of the value
/// where all is above zero, as stresses and deflections follow a thickness,
/// else a straight line.
fn crossing(x: [f64; 2], y: [f64; 2], level: f64) -> f64 {
    let is_power = x.iter().chain(&y).all(|v| *v > 0.0) && level > 0.0;
    let line = |x: [f64; 2], y: [f64; 2], level: f64| {
        x[0] + (x[1] - x[0]) * (level - y[0]) / (y[1] - y[0])
    };
    match is_power {
        true => line(x.map(f64::ln), y.map(f64::ln), level.ln()).exp(),
        false => line(x, y, level),
    }
}

/// Looks for the limit of `goal` between `ends`; `solve` computes the result
/// at a value, and is told how many it computed before.
fn search(
    goal: &Goal,
    kind: ParamKind,
    ends: [f64; 2],
    solve: &mut dyn FnMut(usize, f64) -> Result<f64, Found>,
) -> Found {
    let mut search = Search {
        goal,
        kind,
        tried: Vec::new(),
        solve,
    };
    search.run(ends).unwrap_or_else(|stopped| stopped)
}

impl Bench<'_> {
    /// Looks for the value of parameter `which` at which `goal` is reached,
    /// the others as `design` has them. The designs computed become rows of
    /// the table.
    pub(crate) fn find(
        &mut self,
        goal: &Goal,
        which: usize,
        ends: [f64; 2],
        design: &[f64],
    ) -> Found {
        let Some(kind) = self.study.varied.get(which).map(|v| v.kind) else {
            return Found::NoResult;
        };
        // It ends when it is near enough: `MOST` is no total.
        progress::begin_work(&self.name, "progress_search", None);
        let mut left = f64::NAN;
        search(goal, kind, ends, &mut |done, value| {
            let mut values = design.to_vec();
            if let Some(own) = values.get_mut(which) {
                *own = value;
            }
            let (study, a) = (self.study, &self.analysis);
            if let Err(why) = study.fill_formulas(a, &mut values) {
                let why = why.text(self.lang);
                return Err(Found::Failed { value, why });
            }
            if study.keeps_relations(a, &values) != Ok(true) {
                let why = crate::i18n::tr(self.lang, "ana_relation_broken").to_owned();
                return Err(Found::Failed { value, why });
            }
            if !progress::feature(done, &self.described(&values)) {
                return Err(Found::Stopped);
            }
            progress::round(done + 1, left, NEAR);
            let row = self.row(&values).ok_or(Found::Stopped)?;
            if let DesignOutcome::Failed(why) = &row.outcome {
                let why = why.clone();
                return Err(Found::Failed { value, why });
            }
            let result = self.analysis.result_of(self.study, &row, &goal.result);
            left = result.map_or(f64::NAN, |r| ((r - goal.limit) / goal.limit).abs());
            result.ok_or(Found::NoResult)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::DesignResult;

    fn found(
        goal: Goal,
        kind: ParamKind,
        ends: [f64; 2],
        f: impl Fn(f64) -> f64,
    ) -> (Found, usize) {
        let mut count = 0;
        let out = search(&goal, kind, ends, &mut |_, x| {
            count += 1;
            Ok(f(x))
        });
        (out, count)
    }

    #[test]
    fn the_thinnest_wall_with_a_safety_factor_is_found_in_few_steps() {
        // A plate in bending: the factor grows with the square of its
        // thickness and is 1.5 at sqrt(1.5 / 0.06) = 5.
        let goal = Goal {
            result: DesignResult::Safety,
            limit: 1.5,
            side: None,
        };
        let (out, count) = found(goal, ParamKind::Length, [2.0, 12.0], |t| 0.06 * t * t);
        let Found::Between { keeps, breaks } = out else {
            panic!("{out:?}");
        };
        assert!(keeps.result >= 1.5 && keeps.result < 1.51, "{keeps:?}");
        assert!((5.0..5.02).contains(&keeps.value), "{keeps:?}");
        assert!(breaks.value < 5.0);
        assert!(count <= 4, "{count} designs");
    }

    #[test]
    fn a_whole_number_ends_at_its_neighbour() {
        // The stress falls with the number of ribs: 90 MPa from 5 on.
        let goal = Goal {
            result: DesignResult::VonMises,
            limit: 90.0,
            side: None,
        };
        let (out, _) = found(goal, ParamKind::Integer, [1.0, 12.0], |n| 440.0 / n);
        let Found::Between { keeps, breaks } = out else {
            panic!("{out:?}");
        };
        assert_eq!((keeps.value, breaks.value), (5.0, 4.0));
    }

    #[test]
    fn a_limit_that_is_never_reached_or_only_inside_is_told_apart() {
        let goal = Goal {
            result: DesignResult::Displacement,
            limit: 1.0,
            side: None,
        };
        let (out, count) = found(goal.clone(), ParamKind::Real, [0.0, 10.0], |x| 5.0 + x);
        assert_eq!(count, 2 + LOOKED);
        let Found::Never { all_keep, nearest } = out else {
            panic!("{out:?}");
        };
        assert!(!all_keep && nearest.value == 0.0);
        // Both ends are above it, the middle is below.
        let (out, _) = found(goal, ParamKind::Real, [0.0, 10.0], |x| {
            (x - 5.0) * (x - 5.0) / 4.0
        });
        assert!(matches!(out, Found::Between { keeps, .. } if keeps.result <= 1.0));
    }
}
