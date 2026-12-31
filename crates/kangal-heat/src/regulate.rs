// SPDX-License-Identifier: AGPL-3.0-or-later
//! The state in which every regulated load has the part its rule gives at the
//! temperature it makes. The more acts the warmer it gets, so one part fits; it
//! is enclosed from both sides and cannot jump to and fro at a kink.
//! Design: `docs/design/heat.md`, "Regulated heat".

use crate::curve::Moment;
use crate::error::HeatError;
use crate::settle::{Settled, Settler, Storing};
use crate::switch::Rule;

/// A part is found when no more than this of its reach is missing.
const FOUND: f64 = 1e-6;
/// How often one part is tried, and how often all are gone through when
/// several act on each other.
const TRIES: usize = 60;
const TURNS: usize = 30;

impl Settler<'_, '_> {
    /// Brings `t` to the state in balance at `moment`, with the regulated loads
    /// as they are then. Those that switch on and off have their mean in a
    /// steady state and stay as they are within a step.
    pub fn settle(
        &mut self,
        moment: Moment,
        storing: Option<&Storing>,
        t: &mut [f64],
    ) -> Result<Settled, HeatError> {
        let steady = storing.is_none();
        let rules = self.system.model.switches.iter().enumerate();
        let found = rules.filter(|(_, s)| steady || matches!(s.rule, Rule::By(_)));
        let found: Vec<usize> = found.map(|(k, _)| k).collect();
        let mut last = Settled {
            rounds: 0,
            change: 0.0,
        };
        if found.is_empty() {
            return self.rounds(moment, storing, t);
        }
        for _ in 0..TURNS {
            let mut moved = 0.0;
            for &s in &found {
                let before = self.system.switches.part(s);
                last = self.find(s, moment, storing, t)?;
                let [least, most] = self.system.model.switches[s].rule.reach();
                let change = (self.system.switches.part(s) - before).abs();
                moved = kangal_field::larger(moved, change / (most - least).max(FOUND));
            }
            if found.len() == 1 || moved <= 10.0 * FOUND {
                return Ok(last);
            }
        }
        Err(HeatError::Solve(
            "the regulated loads find no common state: each changes what the others feel".into(),
        ))
    }

    /// Finds the part of switch `s`.
    fn find(
        &mut self,
        s: usize,
        moment: Moment,
        storing: Option<&Storing>,
        t: &mut [f64],
    ) -> Result<Settled, HeatError> {
        let system = self.system;
        let rule = &system.model.switches[s].rule;
        let [least, most] = rule.reach();
        let mut missing = |part: f64| {
            system.switches.set(s, part);
            let how = self.rounds(moment, storing, t)?;
            let left = rule.missing(part, system.switches.felt[s].at(t));
            Ok::<(f64, Settled), HeatError>((left, how))
        };
        let enough = FOUND * (most - least);
        let first = system.switches.part(s).clamp(least, most);
        let (short, how) = missing(first)?;
        if short.abs() <= enough {
            return Ok(how);
        }
        let end = if short > 0.0 { most } else { least };
        let mut a = (first, short);
        let (left, mut how) = missing(end)?;
        let mut b = (end, left);
        // Even the end is not enough: that is all it can do.
        if b.1 == 0.0 || (b.1 > 0.0) == (a.1 > 0.0) {
            return Ok(how);
        }
        for _ in 0..TRIES {
            let part = (a.0 * b.1 - b.0 * a.1) / (b.1 - a.1);
            let left;
            (left, how) = missing(part)?;
            if left.abs() <= enough || (b.0 - a.0).abs() <= enough * FOUND {
                return Ok(how);
            }
            if (left > 0.0) == (b.1 > 0.0) {
                // The other end stands still: it counts half as much.
                a.1 *= 0.5;
            } else {
                a = b;
            }
            b = (part, left);
        }
        Err(HeatError::NotSettled {
            time: None,
            change: how.change,
        })
    }
}
