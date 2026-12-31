// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steps in time: all alike, or each as long as its error allows. That error is told by how far
//! the new values lie off a parabola through the last three, so nothing is solved twice. The
//! rounds of the new step begin with the velocity on that parabola, as long as the last step
//! settled.

use super::edges::Meets;
use super::pacer::{forecast, part_of_error, Pacer};
use super::rounds::{Before, Past, Solver};
use super::settle::Kept;
use super::state::{mean_flow, State};
use crate::heat::HeatField;
use crate::read::Gathered;
use crate::{Flow, FlowError, March, Marched, Round, Time, Watch, Watched};
use glam::DVec3;
use std::iter::Sum;
use std::ops::Mul;

/// The first step that is found is this part of the one that was typed.
const FIRST: f64 = 0.01;
/// No step gets shorter than this part of the one that was typed, whatever its error.
const LEAST: f64 = 1e-3;
/// What the rounds of a step leave, over the error that is wanted.
const LEFT: f64 = 0.1;
/// Rounds of a step that is found, at most.
const ROUNDS: usize = 20;
/// Cells that swing by more than this part of the speed of the flow count for its error.
const SWINGS: f64 = 0.01;
/// The part of the cells that may be crossed faster than asked for.
const FEW: f64 = 1e-3;

/// What the steps are judged by, when they are found from their error.
struct Judge {
    pacer: Pacer,
    /// Cells crossed in a step, at most.
    crossed: f64,
    least: f64,
    /// Of the last steps, the newest first: their times and what was watched then.
    times: Vec<f64>,
    seen: Vec<Vec<f64>>,
    /// The flow at the start, and the cells that have moved off it since.
    first: Vec<DVec3>,
    moved: Vec<bool>,
    /// The largest of each kind of number that is watched.
    largest: Vec<f64>,
    /// Did the rounds of the last step settle?
    rests: bool,
}

impl Solver<'_> {
    /// Steps in time; `moment` gets the time and the flow at those `march` wants to see.
    pub fn in_time(
        &mut self,
        time: Time,
        march: &March,
        watch: &mut Watch,
        moment: &mut dyn FnMut(f64, Flow),
    ) -> Result<Marched, FlowError> {
        let end = time.step * time.steps as f64;
        let mut out = Marched {
            shortest: f64::INFINITY,
            ..Marched::default()
        };
        let mut judge = march.by_error.map(|b| Judge {
            pacer: Pacer::new(b.tolerance, FIRST * time.step),
            crossed: b.crossed,
            least: LEAST * time.step,
            times: vec![0.0],
            seen: vec![self.watched()],
            first: self.state.u.clone(),
            moved: vec![false; self.cells.count()],
            largest: vec![0.0; self.options.watched.len()],
            rests: true,
        });
        let mut gathered = (march.means_from).map(|from| Gathered::new([from, end], &march.tones));
        let mut past = Past {
            states: Vec::new(),
            step: time.step,
            before: time.step,
        };
        let mut keep = march.keep.iter().copied().peekable();
        let (mut at, mut last) = (0.0, time.step);
        self.converged = true;
        loop {
            let over = match judge {
                None => out.steps >= time.steps,
                Some(_) => end - at <= 1e-9 * end,
            };
            if over {
                break;
            }
            self.remember(&mut past, judge.is_some());
            past.before = last;
            let target = keep.peek().copied().unwrap_or(end).min(end);
            let (step, mut now) = match &mut judge {
                None => {
                    past.step = time.step;
                    if let Some(a) = &mut self.arriving {
                        let known = (&mut self.edges, &mut self.state);
                        a.step(&self.cells, known, &self.medium, time.step);
                    }
                    (time.step, self.even_step(&past)?)
                }
                Some(j) => self.found_step(&mut past, j, at, target, watch, &mut out)?,
            };
            out.steps += 1;
            last = step;
            at = match judge {
                None => out.steps as f64 * time.step,
                // To the digit, so that no crumb is left.
                Some(_) if (target - at - step).abs() < 1e-9 * end => target,
                Some(_) => at + step,
            };
            now.round = out.steps;
            now.time = at;
            self.carried_too(&past, &mut now);
            self.report(now, watch)?;
            if let Some(j) = &mut judge {
                let seen = self.rounds.last().map_or(Vec::new(), |r| r.watched.clone());
                j.accept(at, seen, &self.state.u, self.reference());
            }
            out.shortest = out.shortest.min(step);
            out.longest = out.longest.max(step);
            let shown = keep
                .next_if(|k| at >= k - 0.5 * step.min(time.step))
                .is_some();
            let counts = gathered.as_ref().is_some_and(|g| g.begins(at));
            if shown || counts {
                // Without all the rounds so far.
                let rounds = std::mem::take(&mut self.rounds);
                let flow = self.outcome();
                self.rounds = rounds;
                if let Some(g) = gathered.as_mut().filter(|_| counts) {
                    g.add(at, step, &flow);
                }
                if shown {
                    moment(at, flow);
                }
            }
        }
        out.flow = self.outcome();
        out.means = gathered.and_then(|g| g.means(&out.flow));
        Ok(out)
    }

    /// Lays the flow as it is by the earlier ones.
    fn remember(&mut self, past: &mut Past, three: bool) {
        let turn = self.slopes.velocity(&self.cells, &self.state);
        let mean = mean_flow(&self.cells, &self.state.u, &turn);
        let before = Before {
            state: self.state.clone(),
            mean,
            density: self.medium.density.clone(),
            density_face: self.medium.density_face.clone(),
        };
        past.states.insert(0, before);
        past.states.truncate(if three { 3 } else { 2 });
        if let Some(h) = &mut self.heat {
            h.remember(&self.medium.density);
        }
        if let Some(s) = &mut self.substance {
            s.remember(&self.medium.density);
        }
        if let Some(g) = &mut self.gases {
            g.remember(&self.medium.density);
        }
        if let Some(a) = &mut self.age {
            a.remember(&self.medium.density);
        }
        if let Some(t) = &mut self.stirred {
            t.model.remember(&self.medium.density);
        }
    }

    /// The rounds of a step whose length is given.
    fn even_step(&mut self, past: &Past) -> Result<Round, FlowError> {
        let weights = past.weights();
        let mut now = Round::default();
        for round in 1..=self.options.rounds {
            now = self.round(Some(past))?;
            if self.feels_heat() || round == self.options.rounds {
                now.energy = self.warm(Some(weights));
            }
            if self.feels_gases() {
                now.energy = kangal_field::larger(now.energy, self.mix(Some(weights)));
            }
            if now.worst() < self.options.tolerance {
                break;
            }
            self.converged &= round < self.options.rounds;
        }
        Ok(now)
    }

    /// What the flow only carries, once the step stands.
    fn carried_too(&mut self, past: &Past, now: &mut Round) {
        let weights = past.weights();
        if !self.feels_heat() {
            now.energy = self.warm(Some(weights));
            let bends = self.heat.as_ref().is_some_and(HeatField::bends);
            for _ in 1..self.options.rounds * usize::from(bends) {
                if now.energy < self.options.tolerance {
                    break;
                }
                now.energy = self.warm(Some(weights));
            }
        }
        self.spread(Some(weights));
    }

    /// One step of a length that suits its error: thrown away and tried again until it does.
    fn found_step(
        &mut self,
        past: &mut Past,
        judge: &mut Judge,
        at: f64,
        target: f64,
        watch: &Watch,
        out: &mut Marched,
    ) -> Result<(f64, Round), FlowError> {
        let kept = Kept::of(self);
        let most = (judge.crossed * self.crossing()).max(judge.least);
        let wanted = LEFT * judge.pacer.wanted();
        loop {
            // After a start with a jerk every error is large, and steps that went on shrinking
            // would need dozens more to grow again.
            judge.pacer.lengthen(judge.least);
            let step = judge.pacer.step(target - at, most);
            // Shorter is no help any more: it is taken as it comes.
            let forced = step <= judge.least;
            past.step = step;
            let weights = forecast(&judge.times, at + step);
            let guess = carried_on(past, &weights, |s| &s.u);
            // A parabola through longer and longer steps makes what the rounds left over up to
            // twice as large each time: after a step that did not settle they begin from it as
            // it is, as those of even steps do.
            if weights.len() > 1 && judge.rests {
                self.begin_from(past, &weights);
            }
            let tried = self.rounds_until(past, wanted);
            if (watch.stopped)() {
                return Err(FlowError::Stopped);
            }
            let taken = match &tried {
                Ok((_, false)) if !forced => {
                    judge.pacer.halve(step);
                    false
                }
                Err(FlowError::Diverged(_)) if !forced => {
                    judge.pacer.halve(step);
                    false
                }
                Ok(_) => {
                    let error = part_of_error(&judge.times, at + step)
                        .map(|part| part * self.off(judge, &guess, &weights));
                    judge.pacer.after(step, error) || forced
                }
                Err(_) => true,
            };
            if taken {
                let (now, rests) = tried?;
                self.converged &= rests;
                judge.rests = rests;
                out.forced += usize::from(forced);
                return Ok((step, now));
            }
            out.thrown += 1;
            kept.back(self);
        }
    }

    /// Rounds until the velocities change by less than `wanted` of the speed of the flow; false:
    /// they still do.
    fn rounds_until(&mut self, past: &Past, wanted: f64) -> Result<(Round, bool), FlowError> {
        let weights = past.weights();
        let mut now = Round::default();
        for _ in 0..ROUNDS {
            let before = self.state.u.clone();
            now = self.round(Some(past))?;
            if self.feels_heat() {
                now.energy = self.warm(Some(weights));
            }
            if self.feels_gases() {
                now.energy = kangal_field::larger(now.energy, self.mix(Some(weights)));
            }
            let all = self.state.u.iter().zip(&before).zip(self.cells.volume);
            let moved: f64 = all.map(|((a, b), v)| v * (*a - *b).length_squared()).sum();
            let whole: f64 = self.cells.volume.iter().sum();
            if (moved / whole).sqrt() < wanted * self.reference() {
                return Ok((now, true));
            }
        }
        Ok((now, false))
    }

    /// Begins the rounds from the earlier velocities carried on. What stands at the faces
    /// balances as they do, since all count with the same weights. The pressure stays that of
    /// the last step: whether the rounds settle is told by the velocity, which hardly feels it
    /// in short steps, so a fault of it carried on would grow from step to step unseen.
    fn begin_from(&mut self, past: &Past, weights: &[f64]) {
        let s = &mut self.state;
        s.u = carried_on(past, weights, |s| &s.u);
        s.u_at = carried_on(past, weights, |s| &s.u_at);
        s.flux = carried_on(past, weights, |s| &s.flux);
        s.flux_out = carried_on(past, weights, |s| &s.flux_out);
    }

    /// How far the flow lies off the forecast, over its speed: the mean over the cells that
    /// swing, or the worst of what is watched if that is more.
    fn off(&self, judge: &Judge, guess: &[DVec3], weights: &[f64]) -> f64 {
        let (mut sum, mut whole) = (0.0, 0.0);
        let all = self.state.u.iter().zip(guess).zip(self.cells.volume);
        for (((u, g), v), moved) in all.zip(&judge.moved) {
            if *moved {
                sum += v * (*u - *g).length_squared();
                whole += v;
            }
        }
        let cells = match whole > 0.0 {
            true => (sum / whole).sqrt() / self.reference(),
            false => 0.0,
        };
        let now = self.watched();
        let watched = now.iter().enumerate().map(|(k, v)| {
            let old = judge.seen.iter().zip(weights);
            let carried: f64 = old.map(|(s, w)| s[k] * w).sum();
            let most = judge.size(k, &self.options.watched);
            match most > 0.0 && self.options.watched[k].is_whole() {
                true => (v - carried).abs() / most.max(v.abs()),
                false => 0.0,
            }
        });
        watched.filter(|v| v.is_finite()).fold(cells, f64::max)
    }

    /// The speed the flow is measured by: that at which it enters, or that of its walls; else
    /// the largest in it, m/s.
    fn reference(&self) -> f64 {
        let known = self.edges.meets.iter().map(|m| match m {
            Meets::Velocity(v) | Meets::Wall(v) => v.length(),
            _ => 0.0,
        });
        let known = known.fold(0.0, kangal_field::larger);
        let free = || {
            self.state
                .u
                .iter()
                .map(|u| u.length())
                .fold(0.0, kangal_field::larger)
        };
        match known > 0.0 {
            true => known,
            false => free().max(f64::MIN_POSITIVE),
        }
    }

    /// How long the flow needs for a cell, but for the few it passes fastest, s.
    fn crossing(&self) -> f64 {
        let mut passes = vec![0.0; self.cells.count()];
        for (i, a, b, _) in self.cells.inner() {
            let flow = 0.5 * self.state.flux[i].abs();
            passes[a] += flow;
            passes[b] += flow;
        }
        for (i, c, _) in self.cells.outer() {
            passes[c] += 0.5 * self.state.flux_out[i].abs();
        }
        let mut long: Vec<f64> = (passes.iter().zip(self.cells.volume))
            .zip(&self.medium.density)
            .map(|((p, v), d)| d * v / p.max(f64::MIN_POSITIVE))
            .collect();
        let few = (FEW * long.len() as f64) as usize;
        *long.select_nth_unstable_by(few, f64::total_cmp).1
    }
}

/// The values `of` the earlier flows, each counted with its weight.
fn carried_on<T>(past: &Past, weights: &[f64], of: impl Fn(&State) -> &Vec<T>) -> Vec<T>
where
    T: Copy + Mul<f64, Output = T> + Sum,
{
    let all: Vec<_> = (past.states.iter().map(|b| of(&b.state)).zip(weights)).collect();
    let count = all.first().map_or(0, |(v, _)| v.len());
    (0..count)
        .map(|i| all.iter().map(|(v, w)| v[i] * **w).sum())
        .collect()
}

impl Judge {
    /// What a change of the number `which` is measured by: a force across the stream is small
    /// beside the one along it, so forces are by the largest of them.
    fn size(&self, which: usize, wanted: &[Watched]) -> f64 {
        let is_force = |k: usize| matches!(wanted[k], Watched::Force { .. });
        let own = |k: &usize| *k == which || (is_force(*k) && is_force(which));
        let all = (0..wanted.len()).filter(own);
        all.map(|k| self.largest[k]).fold(0.0, kangal_field::larger)
    }

    /// The step ended at `at`, with this to be seen.
    fn accept(&mut self, at: f64, seen: Vec<f64>, u: &[DVec3], reference: f64) {
        for (most, v) in self.largest.iter_mut().zip(&seen) {
            if v.is_finite() {
                *most = kangal_field::larger(*most, v.abs());
            }
        }
        for ((moved, u), first) in self.moved.iter_mut().zip(u).zip(&self.first) {
            *moved |= (*u - *first).length() > SWINGS * reference;
        }
        self.times.insert(0, at);
        self.times.truncate(3);
        self.seen.insert(0, seen);
        self.seen.truncate(3);
    }
}

impl Watched {
    /// Is it a number of the whole flow, and not of one place, where a small thing may turn all?
    fn is_whole(&self) -> bool {
        !matches!(self, Watched::Pressure(_) | Watched::Speed(_))
    }
}
