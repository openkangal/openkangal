// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way beyond the largest load: a stage whose load is found, not given.
//! Each step moves one unknown, the one that moves most, by a given amount;
//! the factor of the loads follows and may fall. Design:
//! `docs/design/nonlinear.md`, "Beyond the largest load".
//!
//! Beyond the peak the stiffness has one direction in which it is negative.
//! With a stiff spring on the unknown that is moved it is positive again and
//! can be factorised; the two equations of `led_correction` take the
//! spring out exactly.

use super::forces::{Factors, Forces};
use super::joints::Past;
use super::newton::{distance, norm, Balanced, Failure, Newton, State};
use super::steps::{between, most_gained, telling, Early, Way};
use super::{NonlinearError, Reached};

/// The spring against the stiffness of the unknown itself.
const SPRING: f64 = 1e3;
/// A failed step is taken again at this part of its size.
const CUT: f64 = 0.4;
const GROWTH: f64 = 1.5;
/// Corrections up to which a step was easy.
const EASY: usize = 6;
/// Steps cut so often in a row end the way.
const CUTS: usize = 12;

/// How a way beyond the largest load is followed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follow {
    /// It ends when the load has fallen to this part of its largest value.
    pub down_to: f64,
    /// It ends after this many steps.
    pub steps: usize,
    /// No node moves further than this in one step.
    pub largest: f64,
}

/// A step under way.
struct Led<'a> {
    /// The unknown that is moved, and where to.
    unknown: usize,
    place: f64,
    from: &'a Factors,
    to: &'a Factors,
}

/// A step that came into balance, and the part of the stage it stands at.
struct Placed {
    balanced: Balanced,
    part: f64,
}

impl Newton<'_> {
    /// The forces of the loads that a whole stage adds, on the unknowns.
    fn added(&self, u: &[f64], from: &Factors, to: &Factors) -> Vec<f64> {
        let outer = |f: &Factors| self.ready.outer(u, f);
        let both = outer(to).into_iter().zip(outer(from));
        self.ready
            .equations()
            .gather(&both.map(|(a, b)| a - b).collect::<Vec<_>>())
    }

    /// The change of the unknowns and of the part of the stage under the
    /// remainder `left`.
    fn led_correction(
        &self,
        led: &Led,
        forces: &Forces,
        q: &[f64],
        left: &[f64],
        added: &[f64],
    ) -> Result<(Vec<f64>, f64), Failure> {
        let equations = self.ready.equations();
        let mut k = forces.matrix.clone().expect("asked for");
        let i = led.unknown;
        let at = k.position(i, i).ok_or(Failure::Soft)?;
        let spring = SPRING * k.vals[at].abs();
        k.vals[at] += spring;
        let factor = equations.factor(&k, self.stopped)?;
        let mut unit = vec![0.0; q.len()];
        unit[i] = spring;
        let (a, b, d) = (
            factor.solve(left)?,
            factor.solve(added)?,
            factor.solve(&unit)?,
        );
        // K dq = left + added dp, and dq[i] = go.
        let go = led.place - q[i];
        let part = ((1.0 - d[i]) * go - a[i]) / b[i];
        if !part.is_finite() {
            return Err(Failure::Soft);
        }
        let step = (a.iter().zip(&b).zip(&d))
            .map(|((a, b), d)| a + part * b + go * d)
            .collect();
        Ok((step, part))
    }

    /// Brings the model into balance with the unknown at its place, from the
    /// guess `q`, `part`.
    fn lead(
        &mut self,
        start: &State,
        led: &Led,
        mut q: Vec<f64>,
        mut part: f64,
        follow: &mut dyn FnMut(usize, Option<f64>) -> bool,
    ) -> Result<Placed, Failure> {
        let control = self.ready.study.control;
        let ask = self.ask(true, true, 0.0);
        let mut change = f64::INFINITY;
        for iteration in 1..=control.iterations + 1 {
            let aim = between(led.from, led.to, part);
            let u = self.all(&q, aim.moved);
            let forces = (self.ready).forces(&u, &aim, &start.memories, &start.past, ask, None)?;
            let left = self.ready.equations().gather(&forces.left());
            let rest = self.rest(&forces, &left);
            if !rest.is_finite() {
                return Err(Failure::NoBalance(rest));
            }
            let moved = distance(&u, &start.u);
            if rest <= control.force && change <= control.motion * moved {
                return Ok(Placed {
                    balanced: Balanced {
                        state: State {
                            factors: aim,
                            q,
                            past: self.after(&u, start),
                            u,
                            memories: forces.memories.clone(),
                        },
                        forces,
                        iterations: iteration - 1,
                        effort: iteration - 1,
                        left: rest,
                    },
                    part,
                });
            }
            if iteration > control.iterations {
                return Err(self.no_balance(&left, rest));
            }
            if !follow(iteration, Some(rest)) {
                return Err(Failure::Stopped);
            }
            let added = self.added(&u, led.from, led.to);
            let (step, more) = self.led_correction(led, &forces, &q, &left, &added)?;
            q.iter_mut().zip(&step).for_each(|(q, d)| *q += d);
            part += more;
            change = norm(&step);
        }
        unreachable!("the last round returns")
    }

    /// What the joints remember after a step.
    fn after(&self, u: &[f64], start: &State) -> Past {
        let mut past = start.past.clone();
        (self.ready.joints).keep(&self.ready.meeting().touching, u, &start.factors, &mut past);
        past
    }

    /// How the unknowns begin to move with the load at `state`.
    fn onset(&self, state: &State, from: &Factors, to: &Factors) -> Result<Vec<f64>, Failure> {
        let ask = self.ask(true, true, 0.0);
        let forces = (self.ready).forces(
            &state.u,
            &state.factors,
            &state.memories,
            &state.past,
            ask,
            None,
        )?;
        let k = forces.matrix.as_ref().expect("asked for");
        let factor = self.ready.equations().factor(k, self.stopped)?;
        Ok(factor.solve(&self.added(&state.u, from, to))?)
    }
}

/// The unknown that moves most.
fn leader(step: &[f64]) -> usize {
    let all = step.iter().enumerate();
    all.max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .map_or(0, |(i, _)| i)
}

impl Way<'_> {
    /// Goes along a stage whose load is found. Gives what ended it before its
    /// last factor or the end the caller asked for.
    pub(super) fn follow(
        &mut self,
        stage: usize,
        how: Follow,
        from: &Factors,
        to: &Factors,
    ) -> Result<Option<(f64, Early)>, NonlinearError> {
        let first = self.ready.study.control.first;
        let mut reached = 0.0;
        let mut peak: f64 = 0.0;
        // The last step, or the one to begin with, and the part it added.
        let mut step = match self.newton.onset(&self.state, from, to) {
            Ok(v) => v.into_iter().map(|x| first * x).collect::<Vec<_>>(),
            Err(f) => return self.ended(reached, f),
        };
        let mut added = first;
        let mut grow: f64 = 1.0;
        let mut cuts = 0;
        for _ in 0..how.steps {
            self.begin_anew();
            loop {
                let i = leader(&step);
                grow = grow.min(how.largest / step[i].abs());
                let guess: Vec<f64> = (self.state.q.iter().zip(&step))
                    .map(|(q, d)| q + grow * d)
                    .collect();
                let led = Led {
                    unknown: i,
                    place: guess[i],
                    from,
                    to,
                };
                let aim = reached + grow * added;
                let number = self.record.history.len();
                let stopped = self.newton.stopped;
                let place = [reached, aim];
                let mut told = telling(&mut *self.progress, stopped, stage, place, number);
                let placed = self.newton.lead(&self.state, &led, guess, aim, &mut told);
                drop(told);
                let placed = placed.and_then(|p| {
                    let gained = most_gained(&self.state.memories, &p.balanced.state.memories);
                    if !(gained <= self.ready.study.control.strain) {
                        Err(Failure::NoBalance(p.balanced.left))
                    } else {
                        Ok(p)
                    }
                });
                match placed {
                    Ok(p) => {
                        let done = p.balanced;
                        step = (done.state.q.iter().zip(&self.state.q))
                            .map(|(a, b)| a - b)
                            .collect();
                        added = p.part - reached;
                        reached = p.part;
                        grow = if done.iterations <= EASY { GROWTH } else { 1.0 };
                        cuts = 0;
                        self.take(
                            Reached {
                                stage,
                                part: reached,
                            },
                            done,
                        );
                        break;
                    }
                    Err(Failure::Stopped) => return Ok(Some((reached, Early::Stopped))),
                    Err(f @ Failure::TooLarge(_)) => return self.ended(reached, f),
                    Err(f) => {
                        cuts += 1;
                        grow *= CUT;
                        if cuts > CUTS {
                            return self.ended(reached, f);
                        }
                    }
                }
            }
            peak = peak.max(reached);
            if reached >= 1.0 || reached <= how.down_to * peak {
                return Ok(None);
            }
        }
        Ok(None)
    }
}
