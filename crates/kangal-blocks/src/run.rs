// SPDX-License-Identifier: AGPL-3.0-or-later
//! A diagram over time. Between two events the step follows the error; where
//! something switches, the moment is searched for by taking the step again,
//! shorter, until it ends just behind it.

use crate::diagram::Diagram;
use crate::step::{Lost, Stepper};
use crate::system::{Standing, System};
use crate::BlockError;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Times {
    pub start: f64,
    pub stop: f64,
    /// The longest step, s; none: as the error allows.
    pub longest: Option<f64>,
    /// The part of a value that may be wrong in a step.
    pub rel: f64,
}

/// Something that happened.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub t: f64,
    pub block: String,
    pub what: &'static str,
}

#[derive(Debug, Default)]
pub struct Ran {
    pub times: Vec<f64>,
    /// For each output that was watched its values; at a jump one time stands
    /// twice.
    pub lines: Vec<Vec<f64>>,
    pub moments: Vec<Moment>,
    /// How many more happened than are kept.
    pub more: usize,
    pub steps: usize,
    /// A block wanted the end before the time was over.
    pub ended: bool,
}

/// Values that are kept in all, and events.
const MOST_VALUES: usize = 40_000_000;
const MOST_MOMENTS: usize = 10_000;
/// Events one after the other without time going on.
const CROWD: usize = 1000;
/// Rounds in which one event sets off others.
const ROUNDS: usize = 100;

struct Course<'a> {
    system: System,
    stepper: Stepper,
    y: Vec<f64>,
    memory: Vec<f64>,
    t: f64,
    watched: Vec<usize>,
    span: f64,
    out: Ran,
    /// Since when events follow each other without a pause, and how many.
    crowd: (f64, usize),
    go_on: &'a mut dyn FnMut(f64) -> bool,
}

/// Takes `diagram` over `times`; `watched` are blocks with the number of an
/// output. `go_on` hears the part that is done and says whether to go on.
pub fn run(
    diagram: Diagram,
    watched: &[(usize, usize)],
    times: Times,
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Result<(Ran, Standing), BlockError> {
    let span = times.stop - times.start;
    let is_good = span > 0.0 && span.is_finite() && (1e-12..0.1).contains(&times.rel);
    if !is_good || times.longest.is_some_and(|l| l.is_nan() || l <= 0.0) {
        return BlockError::drawn("the end lies after the start, and the error is a small part");
    }
    let system = System::of(diagram)?;
    let place = |(p, o): &(usize, usize)| system.output(*p, *o);
    let watched: Option<Vec<usize>> = watched.iter().map(place).collect();
    let Some(watched) = watched else {
        return BlockError::drawn("an output that is looked at is not there");
    };
    let mut course = Course {
        stepper: Stepper::new(&system, times.rel),
        y: system.start.clone(),
        memory: system.memory.clone(),
        t: times.start,
        out: Ran {
            lines: vec![Vec::new(); watched.len()],
            ..Ran::default()
        },
        watched,
        span,
        system,
        crowd: (times.start, 0),
        go_on,
    };
    course.follow(times)?;
    let standing = Standing {
        system: course.system,
        t: course.t,
        y: course.y,
        memory: course.memory,
    };
    Ok((course.out, standing))
}

impl Course<'_> {
    fn follow(&mut self, times: Times) -> Result<(), BlockError> {
        self.stepper.see(&self.y);
        self.settle()?;
        self.event()?;
        let longest = [times.longest, self.system.longest()];
        let longest = longest.into_iter().flatten().fold(self.span, f64::min);
        let mut h = self.first_step().min(longest);
        while self.t < times.stop && !self.out.ended {
            if !(self.go_on)((self.t - times.start) / self.span) {
                return Err(BlockError::Stopped);
            }
            let next = self.system.next(self.t, &self.memory);
            let to = next.map_or(times.stop, |n| n.min(times.stop));
            let room = to - self.t;
            // No sliver is left before it.
            h = h.min(longest);
            let own = match h {
                h if h >= room => room,
                h if 2.0 * h > room => 0.5 * room,
                h => h,
            };
            let tried = (self.stepper).step(&self.system, self.t, own, &self.y, &self.memory);
            let tried = match tried {
                Ok(tried) if tried.error <= 1.0 => tried,
                other => {
                    let by = match &other {
                        Ok(t) => (0.9 * t.error.powf(-0.25)).clamp(0.1, 0.5),
                        Err(_) => 0.25,
                    };
                    h = own * if by.is_finite() { by } else { 0.1 };
                    if h < 1e-14 * self.span.max(self.t.abs()) {
                        return Err(self.stuck(other.err()));
                    }
                    continue;
                }
            };
            self.out.steps += 1;
            self.stepper.grow_older();
            let error = tried.error;
            let is_whole = own == room;
            let end = if is_whole { to } else { self.t + own };
            let (y, end, switched) = self.up_to_switch(tried.y, own, end);
            self.y = y;
            self.t = end;
            self.stepper.see(&self.y);
            let room = &mut self.stepper.room;
            (self.system).signals(self.t, &self.y, &self.memory, room);
            if (self.system).put_back(self.t, &mut self.y, &self.memory, room)? {
                (self.system).signals(self.t, &self.y, &self.memory, room);
            }
            let happens = switched || (is_whole && next == Some(to));
            self.pass(!happens)?;
            self.keep()?;
            if happens {
                self.event()?;
                self.crowded()?;
            }
            // A step that stays the same needs no new factors, and one that
            // was cut short says little about how long it can be.
            let by = (0.9 * error.max(1e-8).powf(-0.25)).clamp(0.2, 5.0);
            if own < h {
                h = if by < 1.0 { own * by } else { h.max(own * by) };
            } else if !(1.0..1.3).contains(&by) {
                h = own * by;
            }
        }
        Ok(())
    }

    /// A small part of the time the fastest unknown takes to change.
    fn first_step(&mut self) -> f64 {
        let mut rates = vec![0.0; self.system.size];
        let room = &mut self.stepper.room;
        (self.system).rates(self.t, &self.y, &self.memory, room, &mut rates);
        let mut h = 1e-3 * self.span;
        for (i, r) in rates.iter().enumerate() {
            if self.system.has_slope[i] && r.abs() > 0.0 {
                h = h.min(0.01 * self.stepper.seen[i].max(1e-3) / r.abs());
            }
        }
        h.max(1e-9 * self.span)
    }

    /// The smallest of what holds at `y`, each against `sizes`, and all of
    /// them.
    fn lowest(&mut self, t: f64, y: &[f64], sizes: Option<&[f64]>) -> (f64, Vec<f64>) {
        let room = &mut self.stepper.room;
        self.system.signals(t, y, &self.memory, room);
        let mut all = Vec::new();
        self.system.holds(t, y, &self.memory, room, &mut all);
        let size = |i: usize| sizes.map_or(1.0, |s| s[i].abs().max(f64::MIN_POSITIVE));
        let own = all.iter().enumerate().map(|(i, z)| z / size(i));
        (own.fold(f64::INFINITY, f64::min), all)
    }

    /// If something switched on the way to `y`, the values just behind the
    /// first time it did.
    fn up_to_switch(&mut self, y: Vec<f64>, h: f64, end: f64) -> (Vec<f64>, f64, bool) {
        let (lowest, sizes) = self.lowest(end, &y, None);
        if lowest >= 0.0 {
            return (y, end, false);
        }
        let begin = self.y.clone();
        // What falls below 0 is -1 at the end of the step.
        let (at_start, _) = self.lowest(self.t, &begin, Some(&sizes));
        let mut low = (0.0, at_start.max(0.0));
        let mut high = (h, -1.0);
        let mut best = (y, end);
        let within = (1e-12 * self.t.abs()).max(1e-10 * h);
        let mut side = 0i32;
        for round in 0..100 {
            let width = high.0 - low.0;
            if width <= within {
                break;
            }
            let cut = low.0 + width * low.1 / (low.1 - high.1);
            // A little inside, and in the middle when the line does not help.
            let at = match cut.is_finite() && round % 8 != 7 {
                true => cut.clamp(low.0 + 0.25 * within, high.0 - 0.25 * within),
                false => low.0 + 0.5 * width,
            };
            let tried = (self.stepper).step(&self.system, self.t, at, &begin, &self.memory);
            let Ok(tried) = tried else {
                break;
            };
            let t = self.t + at;
            let (z, _) = self.lowest(t, &tried.y, Some(&sizes));
            if z < 0.0 {
                high = (at, z);
                best = (tried.y, t);
                if side > 0 {
                    low.1 *= 0.5;
                }
                side = 1;
            } else {
                low = (at, z);
                if side < 0 {
                    high.1 *= 0.5;
                }
                side = -1;
            }
        }
        (best.0, best.1, true)
    }

    /// Lets everything switch that has to, until nothing does.
    fn event(&mut self) -> Result<(), BlockError> {
        let mut any = self.out.times.is_empty();
        let mut last = 0;
        for _ in 0..ROUNDS {
            let room = &self.stepper.room;
            let done = (self.system).turn(self.t, &mut self.y, &mut self.memory, room);
            if done.is_empty() {
                self.pass(true)?;
                self.settle()?;
                self.out.ended = self.system.is_over(&self.memory);
                self.stepper.see(&self.y);
                self.stepper.forget();
                if any {
                    self.keep()?;
                }
                return Ok(());
            }
            any = true;
            for (part, what) in done {
                last = part;
                if what.is_empty() {
                    continue;
                }
                if self.out.moments.len() < MOST_MOMENTS {
                    self.out.moments.push(Moment {
                        t: self.t,
                        block: self.system.name(part).to_owned(),
                        what,
                    });
                } else {
                    self.out.more += 1;
                }
            }
            self.settle()?;
        }
        let (name, t) = (self.system.name(last), self.t);
        BlockError::unsolved(format!(
            "{name} switches to and fro without end at {t} s: give it a band, or put a delay into the loop"
        ))
    }

    fn settle(&mut self) -> Result<(), BlockError> {
        let done = (self.stepper).settle(&self.system, self.t, &mut self.y, &self.memory);
        let t = self.t;
        done.map_err(|e| match e {
            BlockError::Unsolved(why) => BlockError::Unsolved(format!("{why} (at {t} s)")),
            e => e,
        })
    }

    fn pass(&mut self, settled: bool) -> Result<(), BlockError> {
        let room = &self.stepper.room;
        (self.system).pass(self.t, &self.y, &self.memory, room, settled)
    }

    /// Refuses when events follow each other and time stands still.
    fn crowded(&mut self) -> Result<(), BlockError> {
        if self.t - self.crowd.0 > 1e-7 * self.span {
            self.crowd = (self.t, 0);
            return Ok(());
        }
        self.crowd.1 += 1;
        if self.crowd.1 < CROWD {
            return Ok(());
        }
        let name = self.out.moments.last().map_or("", |m| m.block.as_str());
        let t = self.t;
        BlockError::unsolved(format!(
            "{name} switches faster and faster at {t} s: give it a band, or let it come to rest"
        ))
    }

    fn keep(&mut self) -> Result<(), BlockError> {
        if self.out.times.len().saturating_mul(self.watched.len() + 1) > MOST_VALUES {
            return BlockError::unsolved(
                "more steps than can be kept: take a shorter time, or look at fewer outputs",
            );
        }
        self.out.times.push(self.t);
        for (line, at) in self.out.lines.iter_mut().zip(&self.watched) {
            line.push(self.stepper.room.outputs[*at]);
        }
        Ok(())
    }

    fn stuck(&self, lost: Option<Lost>) -> BlockError {
        let t = self.t;
        BlockError::Unsolved(match lost {
            Some(Lost::Undecided(i)) => {
                let name = self.system.name_of(i);
                format!("{name}: nothing decides the value there (at {t} s)")
            }
            Some(Lost::Unsettled(i)) => {
                let name = self.system.name_of(i);
                format!("{name}: no value is found that fits (at {t} s)")
            }
            None => format!("at {t} s the values change faster than can be followed"),
        })
    }
}
