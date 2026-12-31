// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rounds that follow from each other: what the feedback wires carry, and
//! the ends of docs/design/design-loop.md, "Feedback wires".

use crate::blocks::{Role, MOST, SETTLED};
use crate::history::{End, History, Round, Trouble};
use crate::plan::{most, number, Given, Plan, MOST_ROUNDS};
use crate::round::Done;
use crate::run::Driver;
use kangal_artisan::{GraphError, Value};

pub(crate) struct Follow<'a> {
    plan: &'a Plan<'a>,
    most: usize,
    /// As a part, not percent.
    settled: f64,
    /// Wait for the values to settle also when the conditions hold.
    both: bool,
}

impl<'a> Follow<'a> {
    pub(crate) fn of(plan: &'a Plan<'a>) -> Result<Follow<'a>, GraphError> {
        let repeat = plan.repeat.and_then(|id| plan.graph.graph().node(id));
        Ok(Follow {
            plan,
            most: most(repeat, "Repeat", MOST, MOST_ROUNDS)?,
            settled: number(repeat, "settled", SETTLED).max(0.0) / 100.0,
            both: repeat.and_then(|n| n.options.get("both")) == Some(&Value::Bool(true)),
        })
    }

    fn has_round_block(&self) -> bool {
        let mut all = self.plan.graph.with_role(self.plan.blocks, Role::Round);
        all.next().is_some()
    }

    /// Does another round have other values than the one before?
    pub(crate) fn repeats(&self) -> bool {
        !self.plan.graph.feedback.is_empty() || self.has_round_block()
    }

    /// Is the last of `series` the last round? `next` goes into the one
    /// after.
    fn ended(&self, series: &[Round], next: &[Vec<Value>]) -> Option<End> {
        let last = series.last()?;
        let has_feedback = !self.plan.graph.feedback.is_empty();
        if !self.repeats() {
            return Some(End::Once);
        }
        let settled = has_feedback && is_same(&last.fed, next, self.settled);
        if last.holds == Some(true) && (settled || !self.both || !has_feedback) {
            return Some(End::Holds);
        }
        if settled {
            return Some(End::Settled { holds: last.holds });
        }
        // Rounds that differ by their number alone do not come again.
        if !has_feedback || self.has_round_block() {
            return None;
        }
        let with = series.iter().position(|r| is_same(&r.fed, next, EQUAL))?;
        Some(End::Circles { with })
    }
}

impl Driver for Follow<'_> {
    fn most(&self) -> usize {
        self.most
    }

    fn next(&mut self, history: &History) -> Option<Given> {
        let start = || {
            let wires = self.plan.graph.feedback.iter();
            wires.map(|f| f.start.clone()).collect()
        };
        Some(Given {
            fed: history.next.clone().unwrap_or_else(start),
            ..Given::default()
        })
    }

    fn after(&mut self, done: &Done, history: &mut History) -> Option<End> {
        if let Some(missing) = done.next.iter().position(Option::is_none) {
            // The next run begins anew: this round would only fail again.
            history.next = None;
            let trouble = self.plan.nothing_from(missing, &done.round);
            return Some(End::Failed(trouble));
        }
        let next: Vec<Vec<Value>> = done.next.iter().flatten().cloned().collect();
        if carried(history.series(), &next) > MOST_CARRIED {
            history.next = None;
            let node = self.plan.graph.feedback.first().map(|f| f.from.node);
            let why = format!(
                "the feedback wires carried more than {MOST_CARRIED} values over the rounds: \
                 a list grows with every round"
            );
            return Some(End::Failed(Trouble::new(node, why)));
        }
        let end = self.ended(history.series(), &next);
        history.next = Some(next);
        end
    }
}

/// Every round keeps what the feedback wires carried into it: so many values in
/// all, not more.
const MOST_CARRIED: usize = 1_000_000;

/// How many values the feedback wires carried into the rounds of `series` and
/// carry into the `next`.
fn carried(series: &[Round], next: &[Vec<Value>]) -> usize {
    let all = series.iter().flat_map(|r| &r.fed).chain(next);
    all.map(Vec::len).sum()
}

/// Do lists of values fed back differ by less than `part`?
fn is_same(a: &[Vec<Value>], b: &[Vec<Value>], part: f64) -> bool {
    let near = |a: &Value, b: &Value| match (a, b) {
        // Beside an endless number every other is near: it is like itself alone.
        (Value::Number(a), Value::Number(b)) if a.is_finite() && b.is_finite() => {
            (a - b).abs() <= part * a.abs().max(b.abs())
        }
        _ => a == b,
    };
    let all = |a: &Vec<Value>, b: &Vec<Value>| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(a, b))
    };
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| all(a, b))
}

/// Values this near are the same ones, computed another time.
const EQUAL: f64 = 1e-9;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_all_rounds_carried_is_counted() {
        let list = |n: usize| vec![Value::Integer(1); n];
        let round = |fed| Round {
            fed,
            ..Round::default()
        };
        let series = [round(vec![list(1), list(2)]), round(vec![list(4), list(0)])];
        assert_eq!(carried(&series, &[list(8), list(16)]), 31);
        assert_eq!(carried(&[], &[]), 0);
    }

    #[test]
    fn beside_an_endless_number_nothing_is_the_same() {
        let of = |v: f64| [vec![Value::Number(v)]];
        assert!(is_same(&of(1.0), &of(1.0 + 1e-12), EQUAL));
        assert!(!is_same(&of(1.0), &of(f64::INFINITY), EQUAL));
        assert!(!is_same(&of(f64::NAN), &of(f64::NAN), EQUAL));
    }
}
