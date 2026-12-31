// SPDX-License-Identifier: AGPL-3.0-or-later
//! Temperatures over time. Each step has two implicit stages (the diagonal
//! Runge-Kutta method of order 2 that forgets what is infinitely fast), so
//! a sudden change dies out and does not swing. The step size follows an
//! estimate of the error; steps end on every jump or bend of the loads and
//! on every time to keep. Design: `docs/design/heat.md`, "Over time".

mod events;

use crate::curve::Moment;
use crate::error::HeatError;
use crate::front::Fronts;
use crate::model::HeatModel;
use crate::pieces::in_pieces;
use crate::quality::{HeatQuality, StepQuality};
use crate::recover::{node_flux, FluxError};
use crate::result::{
    Balance, EnclosureFlow, Ended, Flows, HeatHistory, Note, StepSummary, Switched,
};
use crate::schedule::{add_stops, given_spread, limits, stops, Limits};
use crate::settle::{largest, Feed, Settler, Storing};
use crate::steady::{refuse_frozen, steady_state, BEGINNING};
use crate::still::Still;
use crate::system::System;
use crate::{Ends, Keep, SolveOptions, Start, TimeSpan};
use events::Thermostat;
use kangal_field::{FieldInfo, FieldKind, FieldLocation, FieldSeries, Precision, Step, StepKind};

/// Where the first stage ends: 1 - 1/√2.
pub(crate) const STAGE: f64 = 0.292_893_218_813_452_5;
/// The error of the method is this times the cube of the step and the third
/// derivative of the temperature.
pub(crate) const ERROR: f64 = 0.0404;
/// The accuracy asked for by itself, as a part of the temperatures' spread,
/// and its least value, K.
pub(crate) const ACCURACY: f64 = 0.001;
/// Steps without growth after one that had to be made again.
pub(crate) const HOLD: usize = 5;
pub(crate) const LEAST_ACCURACY: f64 = 0.01;

pub(crate) fn over_time(
    model: &HeatModel,
    span: &TimeSpan,
    options: &SolveOptions,
    heard: &mut dyn FnMut(&StepSummary) -> bool,
) -> Result<HeatHistory, HeatError> {
    Ok(over_time_fed(model, span, options, heard, None)?.0)
}

/// Heat from outside the model, and the times at which it jumps or bends.
pub(crate) struct Extra<'s> {
    pub feed: Feed<'s>,
    /// See [`Settler::mixes`].
    pub mixes: bool,
    pub stops: Vec<f64>,
}

/// Gives the temperatures at the end too.
pub(crate) fn over_time_fed(
    model: &HeatModel,
    span: &TimeSpan,
    options: &SolveOptions,
    heard: &mut dyn FnMut(&StepSummary) -> bool,
    extra: Option<Extra>,
) -> Result<(HeatHistory, Vec<Vec<f64>>), HeatError> {
    crate::check::check(model)?;
    check(model, span)?;
    let small = in_pieces(model)?;
    let system = System::new(&small.model, options.stopped)?;
    let mut run = Run::new(model, &system, span, options)?;
    if let Some(extra) = extra {
        run.settler.feed = Some(extra.feed);
        run.settler.mixes = extra.mixes;
        add_stops(&mut run.stops, &extra.stops);
    }
    let start = match &span.start {
        Start::Given(all) => {
            let all = all.iter().enumerate();
            Start::Given(all.map(|(b, t)| small.widened(b, t)).collect())
        }
        other => other.clone(),
    };
    run.begin(&TimeSpan {
        start,
        ..span.clone()
    })?;
    loop {
        if (options.stopped)() || !heard(&run.steps[run.steps.len() - 1]) {
            return Err(HeatError::Stopped);
        }
        if run.time >= span.end || run.ended.is_some() {
            break;
        }
        run.step()?;
    }
    let last = run.by_body();
    Ok((run.finish()?, last))
}

fn check(model: &HeatModel, span: &TimeSpan) -> Result<(), HeatError> {
    let nodes: Vec<usize> = model.bodies.iter().map(|b| b.mesh.nodes.len()).collect();
    check_span(span, &nodes)?;
    match model.bodies.iter().find(|b| b.material.capacity.is_none()) {
        Some(b) => Err(HeatError::NoCapacity(b.name.clone())),
        None => Ok(()),
    }
}

/// Can `span` be computed for bodies with so many `nodes`?
pub(crate) fn check_span(span: &TimeSpan, nodes: &[usize]) -> Result<(), HeatError> {
    let refuse = |what: &str| Err(HeatError::BadValue(what.into()));
    let positive = |v: f64| v > 0.0 && v.is_finite();
    if !positive(span.end) {
        return refuse("the end time");
    }
    let s = &span.size;
    let sizes = [s.accuracy, s.first, s.smallest, s.largest];
    if !sizes.into_iter().flatten().all(positive) {
        return refuse("the size of the steps");
    }
    match &span.keep {
        Keep::Even(0) => return refuse("the number of steps to keep"),
        Keep::At(times) if !times.iter().all(|t| *t >= 0.0 && *t <= span.end) => {
            return refuse("a time to keep");
        }
        _ => {}
    }
    if !span.ends.settled.into_iter().all(positive) {
        return refuse("the change at which it ends");
    }
    if !span.ends.highest.into_iter().all(positive) {
        return refuse("the temperature at which it ends");
    }
    match &span.start {
        Start::Even(t) if !(*t >= 0.0 && t.is_finite()) => return refuse("the start temperature"),
        Start::Given(all) => {
            let fit = all.len() == nodes.len()
                && (all.iter().zip(nodes)).all(|(t, count)| {
                    t.len() == *count && t.iter().all(|t| *t >= 0.0 && t.is_finite())
                });
            if !fit {
                return refuse("the start temperatures");
            }
        }
        _ => {}
    }
    Ok(())
}

/// The error (K) of a step of `size` at one place, from how the speed of its
/// temperature bends between `from`, `middle` and `to`, and the speed at its
/// end. Without a speed `before` the step the bend is taken as large as the
/// slope.
pub(crate) fn bend(size: f64, [from, middle, to]: [f64; 3], before: Option<f64>) -> (f64, f64) {
    let part = STAGE * size;
    let first = (middle - from) / part;
    let second = (to - from) / part - (1.0 - STAGE) / STAGE * first;
    let after = (second - first) / (1.0 - STAGE);
    let bend = match before {
        Some(before) => 2.0 * (after - (first - before) / STAGE),
        None => 2.0 * after,
    };
    (ERROR * size * bend, second)
}

/// A step that was tried.
struct Tried {
    t: Vec<f64>,
    /// K/s at each freedom at the end of the step.
    speed: Vec<f64>,
    error: f64,
    /// The heat (mW) each freedom takes up at the end of the two stages.
    taken: [Vec<f64>; 2],
    middle: Vec<f64>,
    /// How much each switch let act in the two stages.
    parts: [Vec<f64>; 2],
    change: f64,
}

struct Run<'s, 'o> {
    /// As it was given; `system` has its elements in pieces.
    model: &'s HeatModel<'s>,
    system: &'s System<'s>,
    settler: Settler<'s, 'o>,
    /// The times at which a step has to end, rising; those with a jump or
    /// bend of a load are marked.
    stops: Vec<(f64, bool)>,
    keep_all: bool,
    keep: Vec<f64>,
    limits: Limits,
    accuracy: Option<f64>,
    time: f64,
    size: f64,
    /// Steps that may not grow, after one that was too large.
    hold: usize,
    t: Vec<f64>,
    /// How fast the temperatures changed at the end of the last step; `None`
    /// after a sudden change.
    speed: Option<Vec<f64>>,
    /// The lowest and highest temperature met or given.
    spread: [f64; 2],
    reached: Vec<[f64; 2]>,
    still: Still,
    fronts: Fronts,
    kept: Vec<FieldSeries>,
    steps: Vec<StepSummary>,
    /// mJ through each condition and from each source, and stored.
    brought: Vec<f64>,
    made: Vec<f64>,
    rubbed: Vec<f64>,
    current: f64,
    radiated: Vec<EnclosureFlow>,
    stored: f64,
    rounding: f64,
    remainder: f64,
    /// Over all the steps kept.
    flux_error: FluxError,
    judged: StepQuality,
    notes: Vec<Note>,
    thermostats: Vec<Thermostat>,
    /// One for each switch.
    switched: Vec<Switched>,
    ends: Ends,
    /// Is the temperature that ends it met from below?
    rises: bool,
    ended: Option<Ended>,
}

impl<'s, 'o> Run<'s, 'o> {
    fn new(
        model: &'s HeatModel<'s>,
        system: &'s System<'s>,
        span: &TimeSpan,
        options: &SolveOptions<'o>,
    ) -> Result<Run<'s, 'o>, HeatError> {
        let keep = match &span.keep {
            Keep::All => Vec::new(),
            Keep::Even(n) => (0..=*n).map(|i| span.end * i as f64 / *n as f64).collect(),
            Keep::At(times) => {
                let mut times = times.clone();
                times.sort_by(f64::total_cmp);
                times
            }
        };
        let info = FieldInfo {
            name: "temperature".into(),
            unit: "K".into(),
            location: FieldLocation::Node,
            kind: FieldKind::Scalar,
        };
        let series = |b: &crate::HeatBody| {
            let nodes = b.mesh.nodes.len();
            FieldSeries::new(info.clone(), StepKind::Time, nodes, Precision::Single)
        };
        Ok(Run {
            model,
            settler: Settler::new(system, options)?,
            stops: stops(model, &keep, span.end),
            keep_all: span.keep == Keep::All,
            keep,
            limits: Limits {
                first: 0.0,
                smallest: 0.0,
                largest: span.end,
            },
            accuracy: span.size.accuracy,
            time: 0.0,
            size: 0.0,
            hold: 0,
            t: Vec::new(),
            speed: None,
            spread: given_spread(system),
            reached: vec![[f64::MAX, f64::MIN]; model.bodies.len()],
            still: Still::new(system),
            fronts: Fronts::new(system),
            kept: model.bodies.iter().map(series).collect(),
            steps: Vec::new(),
            brought: vec![0.0; model.conditions.len()],
            made: vec![0.0; model.sources.len()],
            current: 0.0,
            rubbed: vec![0.0; model.contacts.len()],
            radiated: (model.enclosures.iter())
                .map(|e| EnclosureFlow {
                    faces: vec![0.0; e.faces.len()],
                    surroundings: 0.0,
                })
                .collect(),
            stored: 0.0,
            rounding: 0.0,
            remainder: 0.0,
            flux_error: FluxError::default(),
            judged: StepQuality::default(),
            notes: Vec::new(),
            thermostats: Vec::new(),
            switched: Vec::new(),
            ends: span.ends,
            rises: true,
            ended: None,
            system,
        })
    }

    fn begin(&mut self, span: &TimeSpan) -> Result<(), HeatError> {
        let system = self.system;
        self.t = match &span.start {
            Start::Even(t) => vec![*t; system.size()],
            Start::Given(all) => {
                let mut t: Vec<f64> = all.iter().flatten().copied().collect();
                let ends = system.rods.iter().flat_map(|r| {
                    let mean = |f: &crate::surface::SurfaceFace| f.pick(&t)[0];
                    [0, 1].map(|i| mean(&r.ends[i][0]))
                });
                let ends: Vec<f64> = ends.collect();
                t.extend(ends);
                // The outside of thin layers starts as the body below them.
                t.resize(system.size(), 0.0);
                for (outside, inside) in system.coats.iter().flat_map(|c| c.pairs()) {
                    t[outside as usize] = t[inside as usize];
                }
                t
            }
            Start::Steady => steady_state(&mut self.settler)?.0,
        };
        self.limits = limits(system, span, &self.t);
        self.size = self.limits.first;
        self.jump(BEGINNING);
        self.look(BEGINNING, &self.t.clone());
        self.begin_switches();
        let flows = self.settler.flows(BEGINNING, &self.t, None)?;
        // At the start the bodies take up whatever is out of balance.
        let outside = flows.enclosures.iter().map(|e| &e.surroundings);
        let stored = flows.conditions.iter().chain(&flows.sources).chain(outside);
        let stored = stored.chain(flows.contacts.iter().map(|c| &c.made));
        let stored = stored.chain([&flows.current]).sum();
        self.record(Flows { stored, ..flows }, 0.0)?;
        self.switch()
    }

    /// Gives the held freedoms their temperature after a jump, and counts
    /// the heat that takes.
    fn jump(&mut self, moment: Moment) {
        for i in 0..self.t.len() {
            let Some(held) = self.system.held(i, moment) else {
                continue;
            };
            if held != self.t[i] {
                let heat = self.system.warmed(i, self.t[i], held);
                if let Some(c) = self.system.holds[i] {
                    self.brought[c as usize] += heat;
                }
                self.stored += heat;
                self.t[i] = held;
                self.speed = None;
                self.fronts.forget();
            }
        }
    }

    /// Widens the spread and the ranges by `t`.
    fn look(&mut self, moment: Moment, t: &[f64]) {
        self.still.look(self.system, moment, t);
        for (r, now) in self.reached.iter_mut().zip(self.system.ranges(t)) {
            *r = [r[0].min(now[0]), r[1].max(now[1])];
            self.spread = [self.spread[0].min(r[0]), self.spread[1].max(r[1])];
        }
    }

    fn accuracy(&self) -> f64 {
        let own = ACCURACY * (self.spread[1] - self.spread[0]);
        self.accuracy.unwrap_or(own.max(LEAST_ACCURACY))
    }

    /// One step, repeated with a smaller size until it is good enough.
    fn step(&mut self) -> Result<(), HeatError> {
        let next = self.stops.partition_point(|s| s.0 <= self.time);
        let (stop, bends) = self.stops[next];
        let mut event = f64::MAX;
        loop {
            let left = stop - self.time;
            let accuracy = self.accuracy();
            let mut size = self.size.min(self.limits.largest);
            // Never a sliver at the end.
            let lands = size >= left * (1.0 - 1e-9);
            size = if lands { left } else { size.min(0.5 * left) };
            let least = self.limits.smallest;
            let fits = (self.fronts).fit(self.system, &self.t, size, least, accuracy, ERROR);
            let fits = fits.min(event);
            let shortened = fits < size;
            let lands = lands && !shortened;
            size = fits;
            let tried = match self.try_step(size) {
                Err(HeatError::NotSettled { change, .. }) if size <= self.limits.smallest => {
                    let time = Some(self.time);
                    return Err(HeatError::NotSettled { time, change });
                }
                Err(HeatError::NotSettled { .. }) => {
                    self.judged.repeated += 1;
                    self.size = (0.25 * size).max(self.limits.smallest);
                    continue;
                }
                other => other?,
            };
            self.fronts.learn(size, tried.error, ERROR);
            let wanted = 0.9 * (accuracy / tried.error.max(1e-3 * accuracy)).cbrt();
            if tried.error > accuracy && size > self.limits.smallest * (1.0 + 1e-9) {
                self.judged.repeated += 1;
                self.hold = HOLD;
                self.size = (size * wanted.clamp(0.1, 0.7)).max(self.limits.smallest);
                continue;
            }
            if let Some(shorter) = self.before_event(&tried, size) {
                event = shorter;
                continue;
            }
            // Small changes of the size are not worth a new factor.
            let steady = self.hold > 0 || wanted < 1.3;
            self.hold = self.hold.saturating_sub(1);
            let factor = if steady {
                wanted.min(1.0)
            } else {
                wanted.min(3.0)
            };
            // A step that ended early for another reason says nothing against
            // the size before.
            let early = (lands && factor > 1.0) || (shortened && factor >= 3.0);
            self.size = (if early {
                self.size.max(size)
            } else {
                size * factor
            })
            .max(self.limits.smallest);
            if tried.error > accuracy {
                self.say_too_coarse();
            }
            self.accept(tried, if lands { stop } else { self.time + size }, size)?;
            if lands && bends {
                self.jump(Moment::From(stop));
                self.speed = None;
                self.fronts.forget();
                self.size = self.size.min(self.limits.first);
            }
            return self.switch();
        }
    }

    fn say_too_coarse(&mut self) {
        let known = |n: &Note| matches!(n, Note::StepsAtLeast { .. });
        if !self.notes.iter().any(known) {
            self.notes.push(Note::StepsAtLeast { time: self.time });
        }
    }

    fn try_step(&mut self, size: f64) -> Result<Tried, HeatError> {
        let (system, count) = (self.system, self.t.len());
        let part = STAGE * size;
        let nothing = vec![0.0; count];
        let rest = (1.0 - STAGE) / STAGE;
        let taken = |known: &[f64], from: &[f64], to: &[f64]| -> Vec<f64> {
            (0..count)
                .map(|i| system.warmed(i, from[i], to[i]) / part - known[i])
                .collect()
        };

        let mut middle = self.t.clone();
        let first = Storing {
            from: &self.t,
            time: part,
            known: &nothing,
        };
        let one = Moment::Until(self.time + part);
        let a = self.settler.settle(one, Some(&first), &mut middle)?;
        let early = taken(&nothing, &self.t, &middle);
        let before = system.switches.all();

        let known: Vec<f64> = early.iter().map(|q| rest * q).collect();
        let mut t = middle.clone();
        let second = Storing {
            from: &self.t,
            time: part,
            known: &known,
        };
        let two = Moment::Until(self.time + size);
        let b = self.settler.settle(two, Some(&second), &mut t)?;
        let late = taken(&known, &self.t, &t);
        refuse_frozen(&t)?;

        let (error, speed) = self.judge(&middle, &t, size);
        Ok(Tried {
            t,
            speed,
            error,
            taken: [early, late],
            middle,
            parts: [before, system.switches.all()],
            change: a.change.max(b.change),
        })
    }

    /// The error (K) of a step, from how the speed of the temperatures bends
    /// over it, and their speed at its end. Given temperatures have none.
    fn judge(&self, middle: &[f64], t: &[f64], size: f64) -> (f64, Vec<f64>) {
        let mut speed = vec![0.0; t.len()];
        let mut errors = vec![0.0; t.len()];
        for i in 0..t.len() {
            let before = self.speed.as_ref().map(|s| s[i]);
            let (error, now) = bend(size, [self.t[i], middle[i], t[i]], before);
            speed[i] = now;
            if self.system.holds[i].is_none() {
                errors[i] = error;
            }
        }
        (largest(&errors), speed)
    }

    fn accept(&mut self, tried: Tried, time: f64, size: f64) -> Result<(), HeatError> {
        let middle = Moment::Until(self.time + STAGE * size);
        let [early, late] = &tried.taken;
        let switches = &self.system.switches;
        switches.set_all(&tried.parts[0]);
        let first = self.settler.flows(middle, &tried.middle, Some(early))?;
        switches.set_all(&tried.parts[1]);
        let second = (self.settler).flows(Moment::Until(time), &tried.t, Some(late))?;
        let parts = [(first, 1.0 - STAGE), (second, STAGE)];
        for (flows, part) in &parts {
            let add = |to: &mut [f64], more: &[f64]| {
                (to.iter_mut().zip(more)).for_each(|(a, b)| *a += part * size * b);
            };
            add(&mut self.brought, &flows.conditions);
            add(&mut self.made, &flows.sources);
            self.current += part * size * flows.current;
            for (all, now) in self.rubbed.iter_mut().zip(&flows.contacts) {
                *all += part * size * now.made;
            }
            for (all, now) in self.radiated.iter_mut().zip(&flows.enclosures) {
                add(&mut all.faces, &now.faces);
                all.surroundings += part * size * now.surroundings;
            }
            self.stored += part * size * flows.stored;
            self.rounding += part * size * flows.rounding;
        }
        self.judged.steps += 1;
        if tried.error >= self.judged.largest_error {
            self.judged.largest_error = tried.error;
            self.judged.at = time;
        }
        self.remainder = kangal_field::larger(self.remainder, tried.change);
        self.follow_switches(&tried, size);
        self.time = time;
        self.look(Moment::Until(time), &tried.t);
        self.t = tried.t;
        let before = self.speed.replace(tried.speed);
        self.look_for_end(before.as_deref(), size);
        self.fronts.follow(&tried.taken[1]);
        let [_, (flows, _)] = parts;
        self.record(flows, tried.error)
    }

    /// The temperatures now at the nodes the bodies were given with.
    fn by_body(&self) -> Vec<Vec<f64>> {
        let mut all = self.system.by_body(&self.t);
        for (t, body) in all.iter_mut().zip(&self.model.bodies) {
            t.truncate(body.mesh.nodes.len());
        }
        all
    }

    /// Notes the state now, and keeps it when it is asked for.
    fn record(&mut self, flows: Flows, error: f64) -> Result<(), HeatError> {
        let ranges = self.system.ranges(&self.t);
        self.steps.push(StepSummary {
            time: self.time,
            lowest: ranges.iter().map(|r| r[0]).fold(f64::MAX, f64::min),
            highest: ranges.iter().map(|r| r[1]).fold(f64::MIN, f64::max),
            flows,
            error,
        });
        let last = self.ended.is_some();
        if !self.keep_all && !last && !self.keep.contains(&self.time) {
            return Ok(());
        }
        // The first moment after a sudden change says nothing of the mesh.
        let judged = self.time > 0.0;
        let by_body = self.by_body();
        for (b, (body, t)) in self.model.bodies.iter().zip(&by_body).enumerate() {
            if judged {
                self.flux_error.add(b, body, t, &node_flux(body, t));
            }
            (self.kept[b].push(Step::new(self.time, ""), t))
                .map_err(|e| HeatError::Solve(e.to_string()))?;
        }
        Ok(())
    }

    fn finish(mut self) -> Result<HeatHistory, HeatError> {
        self.judged.accuracy = self.accuracy();
        let outside = self.radiated.iter().map(|e| &e.surroundings);
        let parts = self.brought.iter().chain(&self.made).chain(&self.rubbed);
        let parts = parts.chain(outside).chain([&self.current]);
        let (flux_error, critical) = std::mem::take(&mut self.flux_error).result();
        let mut notes = self.system.notes.clone();
        notes.append(&mut self.notes);
        notes.extend(self.system.outside(&self.reached));
        notes.extend(self.still.notes(self.model));
        Ok(HeatHistory {
            quality: HeatQuality {
                balance: Balance::of(parts, self.stored, self.rounding),
                remainder: self.remainder,
                flux_error,
                critical,
                view_error: self.system.view_error(),
                steps: Some(self.judged),
            },
            temperature: self.kept,
            steps: self.steps,
            conditions: self.brought,
            sources: self.made,
            enclosures: self.radiated,
            rubbed: self.rubbed,
            current: self.current,
            stored: self.stored,
            notes,
            outside: self.system.coats.iter().map(|c| c.range(&self.t)).collect(),
            leaves: (self.system).leaves(Moment::Until(self.time), &self.t),
            switches: self.switched,
            ended: self.ended,
        })
    }
}
