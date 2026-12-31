// SPDX-License-Identifier: AGPL-3.0-or-later
//! The motion in time under loads given by tables.
//!
//! Between two points of its table a load changes evenly, and for such a load
//! the motion of a mode is known exactly (`oscillator.rs`). So the time step
//! only says how often the motion is written down, not how good it is.

use crate::oscillator::{Oscillator, State};
use crate::patterns::fits;
use crate::{Drive, Excitation, Frame, Layout, Modes, Quantity, ResponseError};

/// The times written down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeSpan {
    /// s, from 0 on.
    pub end: f64,
    /// s.
    pub step: f64,
}

/// Points on the shortest period, so no peak is missed by more than about
/// 1 %.
const PER_PERIOD: f64 = 20.0;

impl TimeSpan {
    /// With the longest step that shows the peaks of every mode.
    pub fn proposed(modes: &Modes, end: f64) -> TimeSpan {
        TimeSpan {
            end,
            step: 1.0 / (PER_PERIOD * modes.highest()),
        }
    }

    /// By how much of a peak a mode of this frequency (Hz) can be missed
    /// between two times: `1 - cos(pi f step)`.
    pub fn missed(&self, frequency: f64) -> f64 {
        let half = std::f64::consts::PI * frequency * self.step;
        1.0 - half.min(std::f64::consts::PI).cos()
    }
}

/// How the motion begins.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Start {
    /// Undeformed and at rest.
    #[default]
    Rest,
    /// At rest, deformed by the loads as they are at the start.
    Settled,
    /// The displacement and the velocity of each mode (the shape times the
    /// mass times the motion), such as a part that hits the ground.
    Moving {
        displacement: Vec<f64>,
        velocity: Vec<f64>,
    },
}

/// Numbers kept for a run: enough for 100 modes at 300 000 times.
const MOST_KEPT: f64 = 3e7;

/// The weights at every time.
#[derive(Clone, Debug)]
pub struct Transient {
    layout: Layout,
    /// s.
    pub times: Vec<f64>,
    /// Displacement, velocity and acceleration of every mode, time after
    /// time.
    modal: Vec<[f64; 3]>,
    /// The same of the rest of every excitation.
    rest: Vec<[f64; 3]>,
    /// The same of every base; zero for loads.
    base: Vec<[f64; 3]>,
}

const FREE: Oscillator = Oscillator {
    omega: 0.0,
    ratio: 0.0,
};

/// Everything that moves, at one time.
struct Moving<'a> {
    excitations: &'a [Excitation],
    own: Vec<Oscillator>,
    modes: Vec<State>,
    bases: Vec<State>,
    now: f64,
}

/// The motion of the modes under `excitations` over `span`.
pub fn transient(
    modes: &Modes,
    excitations: &[Excitation],
    span: TimeSpan,
    start: &Start,
    stopped: &dyn Fn() -> bool,
) -> Result<Transient, ResponseError> {
    let times = check(modes, excitations, span)?;
    let own = |k: usize| Oscillator {
        omega: modes.omega(k),
        ratio: modes.ratio(k),
    };
    let mut moving = Moving {
        excitations,
        own: (0..modes.len()).map(own).collect(),
        modes: begin(modes, excitations, start)?,
        bases: vec![[0.0; 2]; excitations.len()],
        now: 0.0,
    };
    let mut out = Transient {
        layout: Layout {
            modes: modes.len(),
            excitations: excitations.len(),
        },
        modal: Vec::with_capacity(times.len() * modes.len()),
        rest: Vec::new(),
        base: Vec::new(),
        times,
    };
    let breaks = breaks(excitations, span.end);
    let mut next = breaks.iter().copied().peekable();
    for i in 0..out.times.len() {
        if i % 64 == 0 && stopped() {
            return Err(ResponseError::Stopped);
        }
        let time = out.times[i];
        // Through every point of a table before the time to write down.
        while moving.now < time {
            while next.next_if(|b| *b <= moving.now).is_some() {}
            moving.go_to(next.next_if(|b| *b < time).unwrap_or(time));
        }
        out.keep(&moving, 1e-6 * span.step);
    }
    Ok(out)
}

fn check(
    modes: &Modes,
    excitations: &[Excitation],
    span: TimeSpan,
) -> Result<Vec<f64>, ResponseError> {
    excitations.iter().try_for_each(|e| e.check(modes.len()))?;
    let given =
        |e: &Excitation| matches!(e.drive, Drive::Force | Drive::Base(Quantity::Acceleration));
    if !excitations.iter().all(given) {
        return Err(ResponseError::NeedsAcceleration);
    }
    let positive = |v: f64| v > 0.0 && v.is_finite();
    if !(positive(span.end) && positive(span.step)) {
        return Err(ResponseError::BadValue("the time or its step"));
    }
    let steps = (span.end / span.step - 1e-9).ceil().max(1.0);
    if (steps + 1.0) * (modes.len() + 2 * excitations.len()) as f64 > MOST_KEPT {
        return Err(ResponseError::TooManySteps(steps as usize));
    }
    let steps = steps as usize;
    let mut times: Vec<f64> = (0..=steps).map(|i| i as f64 * span.step).collect();
    times[steps] = span.end;
    Ok(times)
}

fn begin(
    modes: &Modes,
    excitations: &[Excitation],
    start: &Start,
) -> Result<Vec<State>, ResponseError> {
    let settled = |k: usize| {
        let force = excitations.iter().map(|e| e.forces[k] * e.curve.at(0.0));
        [force.sum::<f64>() / modes.omega(k).powi(2), 0.0]
    };
    let free = |k: usize| modes.omega(k) == 0.0;
    match start {
        Start::Settled if (0..modes.len()).any(free) => Err(ResponseError::BadValue(
            "a start at rest under loads of a structure that nothing holds",
        )),
        Start::Rest => Ok(vec![[0.0; 2]; modes.len()]),
        Start::Settled => Ok((0..modes.len()).map(settled).collect()),
        Start::Moving {
            displacement,
            velocity,
        } => {
            for list in [displacement, velocity] {
                if list.len() != modes.len() {
                    return Err(ResponseError::WrongLength {
                        what: "the motion at the start",
                        expected: modes.len(),
                        got: list.len(),
                    });
                }
                if !list.iter().all(|v| v.is_finite()) {
                    return Err(ResponseError::BadValue("the motion at the start"));
                }
            }
            let both = displacement.iter().zip(velocity);
            Ok(both.map(|(x, v)| [*x, *v]).collect())
        }
    }
}

/// The times at which a table changes its slope.
fn breaks(excitations: &[Excitation], end: f64) -> Vec<f64> {
    let points = excitations.iter().flat_map(|e| e.curve.points());
    let mut out: Vec<f64> = points.map(|p| p[0]).collect();
    out.retain(|t| *t > 0.0 && *t < end);
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

impl Moving<'_> {
    /// The value of every excitation from now on and its slope up to `to`.
    fn pieces(&self, to: f64) -> Vec<[f64; 2]> {
        let piece = |e: &Excitation| {
            let first = e.curve.at(self.now);
            [first, (e.curve.before(to) - first) / (to - self.now)]
        };
        self.excitations.iter().map(piece).collect()
    }

    /// The force on mode `k` (`i` 0) or its slope (1).
    fn force(&self, pieces: &[[f64; 2]], k: usize, i: usize) -> f64 {
        let each = self.excitations.iter().zip(pieces);
        each.map(|(e, p)| e.forces[k] * p[i]).sum()
    }

    /// `to` is not beyond the next point of a table.
    fn go_to(&mut self, to: f64) {
        let (pieces, time) = (self.pieces(to), to - self.now);
        for k in 0..self.own.len() {
            let [force, slope] = [0, 1].map(|i| self.force(&pieces, k, i));
            self.modes[k] = self.own[k].after(self.modes[k], force, slope, time);
        }
        for ((b, e), p) in self.bases.iter_mut().zip(self.excitations).zip(&pieces) {
            if e.drive != Drive::Force {
                *b = FREE.after(*b, p[0], p[1], time);
            }
        }
        self.now = to;
    }
}

impl Transient {
    /// Writes down where everything is; the slope of the loads is that of the
    /// time `ahead`.
    fn keep(&mut self, moving: &Moving, ahead: f64) {
        let pieces = moving.pieces(moving.now + ahead);
        for (k, ([x, v], o)) in moving.modes.iter().zip(&moving.own).enumerate() {
            let force = moving.force(&pieces, k, 0);
            let a = force - 2.0 * o.ratio * o.omega * v - o.omega * o.omega * x;
            self.modal.push([*x, *v, a]);
        }
        self.rest.extend(pieces.iter().map(|p| [p[0], p[1], 0.0]));
        for ((e, p), [x, v]) in moving.excitations.iter().zip(&pieces).zip(&moving.bases) {
            let moves = e.drive != Drive::Force;
            self.base
                .push(if moves { [*x, *v, p[0]] } else { [0.0; 3] });
        }
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// The weights of the patterns at time number `i`.
    pub fn weights(&self, i: usize, quantity: Quantity, frame: Frame) -> Vec<f64> {
        let (modes, inputs) = (self.layout.modes, self.layout.excitations);
        let order = quantity.order();
        let seen = f64::from(u8::from(frame == Frame::Absolute));
        let row = |all: &[[f64; 3]], n: usize, factor: f64| -> Vec<f64> {
            let own = &all[i * n..(i + 1) * n];
            own.iter().map(|v| factor * v[order]).collect()
        };
        let mut out = row(&self.modal, modes, 1.0);
        out.extend(row(&self.rest, inputs, 1.0));
        out.extend(row(&self.base, inputs, seen));
        out
    }

    /// One value over all times: `patterns` has its number in each pattern.
    pub fn history(
        &self,
        patterns: &[f64],
        quantity: Quantity,
        frame: Frame,
    ) -> Result<Vec<f64>, ResponseError> {
        fits(patterns.len(), self.layout.count())?;
        let at = |i: usize| {
            let weights = self.weights(i, quantity, frame);
            weights.iter().zip(patterns).map(|(w, p)| w * p).sum()
        };
        Ok((0..self.times.len()).map(at).collect())
    }
}
