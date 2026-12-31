// SPDX-License-Identifier: AGPL-3.0-or-later
//! Temperatures of a slice over time, with the steps of the solid engine: two
//! implicit stages, a size that follows the error, and an end on every jump or
//! bend of what acts and on every time to keep. Design:
//! `docs/design/heat.md`, "Over time".

use super::check::check;
use super::points::Cut;
use super::settle::{Flows, Settler, Storing};
use super::steady::steady_state;
use super::system::System;
use super::{SliceHistory, SliceModel};
use crate::curve::{Amount, Coefficient, Moment};
use crate::over_time::{bend, check_span, ACCURACY, HOLD, LEAST_ACCURACY, STAGE};
use crate::steady::{refuse_frozen, BEGINNING};
use crate::{Balance, FaceAction, HeatError, Keep, Note, SolveOptions, Start, Strength, TimeSpan};
use kangal_field::larger;

/// What a step came to.
struct Tried {
    t: Vec<f64>,
    speed: Vec<f64>,
    error: f64,
    /// The flows at the end of each stage.
    flows: [Flows; 2],
}

struct Run<'s, 'o> {
    settler: Settler<'s, 'o>,
    /// Times at which a step ends, rising, and whether something jumps or bends
    /// there.
    stops: Vec<(f64, bool)>,
    /// `None`: every step is kept.
    keep: Option<Vec<f64>>,
    accuracy: Option<f64>,
    first: f64,
    smallest: f64,
    largest: f64,
    time: f64,
    size: f64,
    /// Steps that may not grow, after one that was too large.
    hold: usize,
    t: Vec<f64>,
    speed: Option<Vec<f64>>,
    /// The lowest and the highest temperature met or given.
    spread: [f64; 2],
    reached: Vec<[f64; 2]>,
    rounding: f64,
    out: SliceHistory,
}

pub(super) fn over_time(
    model: &SliceModel,
    span: &TimeSpan,
    options: &SolveOptions,
    heard: &mut dyn FnMut(f64) -> bool,
) -> Result<SliceHistory, HeatError> {
    check(model)?;
    check_span(span, &[model.mesh.nodes.len()])?;
    if span.ends != crate::Ends::default() {
        let words = "on a slice an end before its time".to_string();
        return Err(HeatError::BadValue(words));
    }
    if let Some(b) = model.bodies.iter().find(|b| b.material.capacity.is_none()) {
        return Err(HeatError::NoCapacity(b.name.clone()));
    }
    let system = System::new(model, Cut::Pieces)?;
    let mut run = Run::new(&system, span, options)?;
    while run.time < span.end {
        if (options.stopped)() || !heard(run.time) {
            return Err(HeatError::Stopped);
        }
        run.step()?;
    }
    Ok(run.finish())
}

/// The tables of what acts.
fn amounts<'m>(model: &'m SliceModel) -> Vec<&'m Amount> {
    let mut out = Vec::new();
    for c in &model.conditions {
        match &c.action {
            FaceAction::Temperature(a) | FaceAction::Flow(a) | FaceAction::Flux(a) => out.push(a),
            FaceAction::Convection { film: by, around }
            | FaceAction::Radiation {
                emissivity: by,
                around,
            } => {
                out.push(around);
                if let Coefficient::OverTime(a) | Coefficient::Both(a, _) = by {
                    out.push(a);
                }
            }
            _ => {}
        }
    }
    for s in &model.sources {
        if let Strength::PerVolume(a) | Strength::Total(a) = &s.strength {
            out.push(a);
        }
    }
    out
}

impl<'s, 'o> Run<'s, 'o> {
    fn new(
        system: &'s System<'s>,
        span: &TimeSpan,
        options: &SolveOptions<'o>,
    ) -> Result<Run<'s, 'o>, HeatError> {
        let model = system.model;
        let keep = match &span.keep {
            Keep::All => None,
            Keep::Even(n) => Some(
                (0..=*n)
                    .map(|i| match i == *n {
                        // Exactly, or the last state would be missed.
                        true => span.end,
                        false => span.end * i as f64 / *n as f64,
                    })
                    .collect::<Vec<f64>>(),
            ),
            Keep::At(times) => Some(times.clone()),
        };
        let bends = amounts(model).into_iter().flat_map(|a| a.breaks());
        let others = keep.iter().flatten().copied().chain([span.end]);
        let mut stops: Vec<(f64, bool)> = (bends.map(|t| (t, true)))
            .chain(others.map(|t| (t, false)))
            .filter(|s| s.0 > 0.0 && s.0 <= span.end)
            .collect();
        stops.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        stops.dedup_by(|b, a| a.0 == b.0);

        let mut settler = Settler::new(system, options);
        let t = match &span.start {
            Start::Even(t) => vec![*t; model.mesh.nodes.len()],
            Start::Given(all) => all.iter().flatten().copied().collect(),
            Start::Steady => steady_state(&mut settler)?.0,
        };
        let given = system.given(BEGINNING);
        let all = given.iter().chain(&t);
        let spread = all.fold([f64::MAX, f64::MIN], |s, t| [s[0].min(*t), s[1].max(*t)]);
        let largest = span.size.largest.unwrap_or(span.end);
        let own = (0.01 * span.end).min(0.05 * crossing(system, &t));
        let first = span.size.first.unwrap_or(own).min(largest);
        let mut run = Run {
            settler,
            stops,
            keep,
            accuracy: span.size.accuracy,
            first,
            smallest: span.size.smallest.unwrap_or(1e-3 * first).min(first),
            largest,
            time: 0.0,
            size: first,
            hold: 0,
            t,
            speed: None,
            spread,
            reached: vec![[f64::MAX, f64::MIN]; model.bodies.len()],
            rounding: 0.0,
            out: SliceHistory {
                times: Vec::new(),
                temperature: Vec::new(),
                conditions: vec![0.0; model.conditions.len()],
                sources: vec![0.0; model.sources.len()],
                stored: 0.0,
                balance: Balance::default(),
                steps: 0,
                largest_error: 0.0,
                notes: system.notes.clone(),
            },
        };
        run.jump(BEGINNING);
        run.record();
        Ok(run)
    }

    /// Gives the held nodes their temperature after a jump, and counts the heat
    /// that takes.
    fn jump(&mut self, moment: Moment) {
        let system = self.settler.system;
        let mut next = self.t.clone();
        for (n, t) in next.iter_mut().enumerate() {
            if let Some(held) = system.held(n, moment) {
                *t = held;
            }
        }
        if next == self.t {
            return;
        }
        for (n, heat) in system.warmed(&self.t, &next).into_iter().enumerate() {
            if let Some(c) = system.holds[n] {
                self.out.conditions[c as usize] += heat;
                self.out.stored += heat;
            }
        }
        self.t = next;
        self.speed = None;
    }

    fn accuracy(&self) -> f64 {
        let own = ACCURACY * (self.spread[1] - self.spread[0]);
        self.accuracy.unwrap_or(own.max(LEAST_ACCURACY))
    }

    /// One step, repeated with a smaller size until it is good enough.
    fn step(&mut self) -> Result<(), HeatError> {
        let next = self.stops.partition_point(|s| s.0 <= self.time);
        let (stop, bends) = self.stops[next];
        loop {
            let left = stop - self.time;
            let accuracy = self.accuracy();
            let mut size = self.size.min(self.largest);
            // Never a sliver at the end.
            let lands = size >= left * (1.0 - 1e-9);
            size = if lands { left } else { size.min(0.5 * left) };
            let tried = match self.try_step(size) {
                Err(HeatError::NotSettled { change, .. }) if size <= self.smallest => {
                    let time = Some(self.time);
                    return Err(HeatError::NotSettled { time, change });
                }
                Err(HeatError::NotSettled { .. }) => {
                    self.size = (0.25 * size).max(self.smallest);
                    continue;
                }
                other => other?,
            };
            let wanted = 0.9 * (accuracy / tried.error.max(1e-3 * accuracy)).cbrt();
            if tried.error > accuracy && size > self.smallest * (1.0 + 1e-9) {
                self.hold = HOLD;
                self.size = (size * wanted.clamp(0.1, 0.7)).max(self.smallest);
                continue;
            }
            let most = if self.hold > 0 { 1.0 } else { 3.0 };
            self.hold = self.hold.saturating_sub(1);
            let grown = size * wanted.min(most);
            // A step cut short by a stop says nothing against the size before.
            let grown = if lands { grown.max(self.size) } else { grown };
            self.size = grown.max(self.smallest);
            self.accept(
                tried,
                if lands { stop } else { self.time + size },
                size,
                accuracy,
            );
            if lands && bends {
                self.jump(Moment::From(stop));
                self.speed = None;
                self.size = self.size.min(self.first);
            }
            self.record();
            return Ok(());
        }
    }

    fn try_step(&mut self, size: f64) -> Result<Tried, HeatError> {
        let system = self.settler.system;
        let part = STAGE * size;
        let nothing = vec![0.0; self.t.len()];
        let mut middle = self.t.clone();
        let one = Storing {
            from: &self.t,
            time: part,
            known: &nothing,
        };
        let at = Moment::Until(self.time + part);
        self.settler.settle(at, Some(&one), &mut middle)?;
        let early = self.settler.flows(at, &middle, Some(&one))?;

        let rest = (1.0 - STAGE) / STAGE;
        let taken = one.taken(system, &middle);
        let known: Vec<f64> = taken.iter().map(|q| rest * q).collect();
        let two = Storing {
            from: &self.t,
            time: part,
            known: &known,
        };
        let mut t = middle.clone();
        let at = Moment::Until(self.time + size);
        self.settler.settle(at, Some(&two), &mut t)?;
        let late = self.settler.flows(at, &t, Some(&two))?;
        refuse_frozen(&t)?;

        let mut speed = vec![0.0; t.len()];
        let mut error = 0.0;
        for n in 0..t.len() {
            let before = self.speed.as_ref().map(|s| s[n]);
            let (own, now) = bend(size, [self.t[n], middle[n], t[n]], before);
            speed[n] = now;
            if system.holds[n].is_none() {
                error = larger(error, own.abs());
            }
        }
        Ok(Tried {
            t,
            speed,
            error,
            flows: [early, late],
        })
    }

    fn accept(&mut self, tried: Tried, time: f64, size: f64, accuracy: f64) {
        for (flows, part) in tried.flows.iter().zip([1.0 - STAGE, STAGE]) {
            let add = |to: &mut [f64], more: &[f64]| {
                (to.iter_mut().zip(more)).for_each(|(a, b)| *a += part * size * b);
            };
            add(&mut self.out.conditions, &flows.conditions);
            add(&mut self.out.sources, &flows.sources);
            self.out.stored += part * size * flows.stored;
            self.rounding += part * size * flows.rounding;
        }
        let coarse = |n: &Note| matches!(n, Note::StepsAtLeast { .. });
        if tried.error > accuracy && !self.out.notes.iter().any(coarse) {
            self.out.notes.push(Note::StepsAtLeast { time: self.time });
        }
        self.out.steps += 1;
        self.out.largest_error = larger(self.out.largest_error, tried.error);
        self.time = time;
        self.t = tried.t;
        self.speed = Some(tried.speed);
    }

    /// Widens the ranges by the state now, and keeps it when it is asked for.
    fn record(&mut self) {
        let now = self.settler.system.ranges(&self.t);
        for (r, now) in self.reached.iter_mut().zip(now) {
            *r = [r[0].min(now[0]), r[1].max(now[1])];
            self.spread = [self.spread[0].min(r[0]), self.spread[1].max(r[1])];
        }
        if self.keep.as_ref().is_none_or(|k| k.contains(&self.time)) {
            self.out.times.push(self.time);
            self.out.temperature.push(self.t.clone());
        }
    }

    fn finish(mut self) -> SliceHistory {
        let parts = self.out.conditions.iter().chain(&self.out.sources);
        self.out.balance = Balance::of(parts, self.out.stored, self.rounding);
        let outside = self.settler.system.outside(&self.reached);
        self.out.notes.extend(outside);
        self.out
    }
}

/// The time heat needs to cross a triangle of the body where that is shortest,
/// s.
fn crossing(system: &System, t: &[f64]) -> f64 {
    let mesh = system.model.mesh;
    let mut out = f64::MAX;
    for (n, own) in mesh.triangles.iter().enumerate() {
        let m = &system.model.bodies[mesh.bodies[n] as usize].material;
        let [a, b, c] = [0, 1, 2].map(|k| mesh.nodes[own[k] as usize]);
        let double = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let warm = t[own[0] as usize];
        let k = m.conductivity.tensor(warm, [a[0], a[1], 0.0]);
        let stored = m.capacity.as_ref().map_or(0.0, |c| c.at(warm));
        out = out.min(0.5 * double.abs() * stored / k[0][0].max(k[1][1]));
    }
    out
}
