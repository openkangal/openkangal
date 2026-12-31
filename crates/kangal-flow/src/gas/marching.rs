// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steps in time of a gas: all alike, but one that does not settle is made of shorter ones.

use super::edges::{Last, Meets};
use super::past::Past;
use super::rounds::{wave, Solver};
use super::GasFlow;
use crate::read::Gathered;
use crate::{Flow, FlowError, March, Marched, Round, Time, Watch};

/// A step is halved so often at most.
const HALVES: u32 = 4;
/// It rests when so much of what was off at its start is left.
const LEFT: f64 = 1e-3;
/// The part of the cells that may be crossed faster than told.
const FEW: f64 = 1e-3;

impl Solver<'_> {
    /// All steps as they are given; one that does not settle is taken as it is.
    pub fn in_time(&mut self, time: Time, watch: &mut Watch) -> Result<(), FlowError> {
        let mut past = Past::default();
        self.converged = true;
        self.pace.in_time();
        for step in 1..=time.steps {
            self.remember(&mut past, time.step);
            let (mut now, rests) = self.settle(&past, 0.0)?;
            self.converged &= rests;
            now.round = step;
            now.time = step as f64 * time.step;
            self.report(now, watch)?;
        }
        self.look();
        Ok(())
    }

    /// The same with what is gathered on the way. `told` puts the flow into the terms of the
    /// caller, `moment` gets it at the times `march` wants to see.
    pub fn march(
        &mut self,
        time: Time,
        march: &March,
        told: &dyn Fn(GasFlow) -> Flow,
        watch: &mut Watch,
        moment: &mut dyn FnMut(f64, Flow),
    ) -> Result<Marched, FlowError> {
        let end = time.step * time.steps as f64;
        let mut out = Marched {
            shortest: f64::INFINITY,
            ..Marched::default()
        };
        let mut gathered = (march.means_from).map(|from| Gathered::new([from, end], &march.tones));
        let mut keep = march.keep.iter().copied().peekable();
        let mut past = Past::default();
        self.converged = true;
        self.pace.in_time();
        for step in 1..=time.steps {
            let at = step as f64 * time.step;
            let mut now = self.whole_step(&mut past, time.step, watch, &mut out)?;
            now.round = step;
            now.time = at;
            self.report(now, watch)?;
            let shown = keep.next_if(|k| at >= k - 0.5 * time.step).is_some();
            let counts = gathered.as_ref().is_some_and(|g| g.begins(at));
            if shown || counts {
                // Without all the rounds so far.
                let rounds = std::mem::take(&mut self.rounds);
                self.look();
                let flow = told(self.outcome());
                self.rounds = rounds;
                if let Some(g) = gathered.as_mut().filter(|_| counts) {
                    g.add(at, time.step, &flow);
                }
                if shown {
                    moment(at, flow);
                }
            }
        }
        self.look();
        out.crossed = out.longest / self.crossing();
        out.flow = told(self.outcome());
        out.means = gathered.and_then(|g| g.means(&out.flow));
        Ok(out)
    }

    /// One step, or the shorter ones it needs.
    fn whole_step(
        &mut self,
        past: &mut Past,
        whole: f64,
        watch: &Watch,
        out: &mut Marched,
    ) -> Result<Round, FlowError> {
        // Counted in the shortest there are, so that no crumb is left.
        let (mut left, mut long) = (1u32 << HALVES, 1u32 << HALVES);
        let length = |long: u32| whole * f64::from(long) / f64::from(1u32 << HALVES);
        let mut last = Round::default();
        while left > 0 {
            let before = self.now.clone();
            let model = self.stirred.as_ref().map(|s| s.model.keep());
            self.remember(past, length(long));
            let (now, rests) = loop {
                let tried = self.settle(past, LEFT);
                if (watch.stopped)() {
                    return Err(FlowError::Stopped);
                }
                match tried {
                    Ok((now, rests)) if rests || long == 1 => break (now, rests),
                    Err(FlowError::Diverged(rounds)) if long == 1 => {
                        let at = self.wildest(&before);
                        return Err(FlowError::BlewUp { rounds, at });
                    }
                    Ok(_) | Err(FlowError::Diverged(_)) => {}
                    Err(e) => return Err(e),
                }
                // The same again, shorter.
                self.now.clone_from(&before);
                if let (Some(s), Some(kept)) = (&mut self.stirred, &model) {
                    s.model.back(kept);
                }
                long /= 2;
                out.thrown += 1;
                past.shorter(length(long));
                if let Some(last) = &mut self.edges.last {
                    last.step = length(long);
                }
            };
            let step = length(long);
            self.converged &= rests;
            out.forced += usize::from(!rests);
            out.steps += 1;
            out.shortest = out.shortest.min(step);
            out.longest = out.longest.max(step);
            left -= long;
            last = now;
        }
        Ok(last)
    }

    /// Lays the flow as it is by the earlier ones; the next step is `step` long.
    fn remember(&mut self, past: &mut Past, step: f64) {
        let quiet = |m: &Meets| matches!(m, Meets::Quiet(..));
        if !past.is_empty() && self.edges.meets.iter().any(quiet) {
            // What is remembered belongs to the end of the last step.
            self.look();
        }
        let gas = &self.case.gas;
        // Before the first step the ends have not felt anything yet.
        let at = match past.is_empty() {
            true => (self.cells.outer()).map(|(_, c, _)| self.now[c]).collect(),
            false => self.at.clone(),
        };
        self.edges.last = Some(Last {
            at,
            step,
            size: self.size,
        });
        past.remember(self.now.iter().map(|q| q.held(gas)).collect(), step);
        if let Some(s) = &mut self.stirred {
            let density: Vec<f64> = self.now.iter().map(|q| q.density(gas)).collect();
            s.model.remember(&density);
        }
    }

    /// The rounds of a step; false: it does not rest yet. `left`: this part of what was off at
    /// first may stay.
    fn settle(&mut self, past: &Past, left: f64) -> Result<(Round, bool), FlowError> {
        let mut now = Round::default();
        let mut enough = self.options.tolerance;
        for round in 1..=self.options.rounds {
            now = self.round(Some(past))?;
            self.stir(Some(past.weights()));
            if round == 1 {
                enough = enough.max(left * now.worst());
            }
            if now.worst() < enough {
                return Ok((now, true));
            }
        }
        Ok((now, false))
    }

    /// Where the gas went furthest from what it was, m.
    fn wildest(&self, before: &[super::point::Point]) -> glam::DVec3 {
        let off = |i: usize| {
            let part = (self.now[i].pressure / before[i].pressure).ln().abs();
            // What is no number is the worst.
            if part.is_finite() {
                part
            } else {
                f64::INFINITY
            }
        };
        let worst = (0..before.len()).max_by(|a, b| off(*a).total_cmp(&off(*b)));
        self.cells.centre[worst.unwrap_or(0)]
    }

    /// How long sound with the flow needs for a cell, but for the few it passes fastest, s.
    fn crossing(&self) -> f64 {
        let gas = &self.case.gas;
        let mut passes = vec![0.0; self.cells.count()];
        for (f, moves) in self.cells.faces.iter().zip(&self.moves) {
            for c in [f.from as usize, f.to as usize] {
                passes[c] += 0.5 * wave(gas, &self.now[c], f.area, *moves);
            }
        }
        let mut long: Vec<f64> = (self.cells.volume.iter().zip(&passes))
            .map(|(v, p)| v / p.max(f64::MIN_POSITIVE))
            .collect();
        let few = (FEW * long.len() as f64) as usize;
        *long.select_nth_unstable_by(few, f64::total_cmp).1
    }
}
