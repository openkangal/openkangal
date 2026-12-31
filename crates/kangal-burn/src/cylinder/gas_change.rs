// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cylinder from the opening of the exhaust to the closing of the intake, all gas in it at
//! one temperature. What goes back into the intake keeps its make-up and its warmth and is the
//! first to return; what comes back out of the exhaust is the mean of what left.

use super::gas::Stuff;
use super::run::Point;
use super::steps::{angles, stepped};
use super::valve::{evens, pours};
use super::walls::Doing;
use super::{Breathing, Cylinder};
use crate::BurnError;
use std::f64::consts::TAU;

/// So little of the gas in the cylinder counts as none.
const NONE: f64 = 1e-6;
/// Parts of a step where a valve evens out the pressures fast.
const MOST_PARTS: f64 = 1000.0;

/// An amount of gas: kg that has not burnt, kg that has, and its enthalpy, J.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Lump {
    pub fresh: f64,
    pub burnt: f64,
    pub holds: f64,
}

/// The gas in the cylinder.
#[derive(Clone, Copy, Debug)]
pub(super) struct Held {
    pub fresh: f64,
    pub burnt: f64,
    /// J
    pub energy: f64,
}

pub(super) struct Changed {
    pub held: Held,
    pub work: f64,
    pub to_walls: f64,
    /// What waits in the intake.
    pub back: Lump,
    /// What went out by the exhaust.
    pub out: Lump,
    /// Out of the pipe before the intake, kg.
    pub taken: f64,
}

/// Energy, kg not burnt, kg burnt, work, heat to the walls; what waits in the intake; what went
/// out; what was taken.
type State = [f64; 12];

struct Open<'a> {
    of: &'a Cylinder,
    breathing: Breathing,
}

/// The gas in the cylinder or in a pipe, as it pours.
struct Source {
    pressure: f64,
    t: f64,
    stuff: Stuff,
    /// Burnt gas in it.
    part: f64,
}

impl Source {
    fn pours(&self, area: f64, to: f64) -> f64 {
        let heats = self.stuff.heats(self.t);
        pours(area, [self.pressure, self.t, self.stuff.r, heats], to)
    }
}

impl Open<'_> {
    fn mixed(&self, fresh: f64, burnt: f64) -> (Stuff, f64) {
        let part = (burnt / (fresh + burnt)).clamp(0.0, 1.0);
        let charge = &self.of.charge;
        (charge.fresh.with(&charge.burnt, part), part)
    }

    fn inside(&self, angle: f64, state: &State) -> Result<Source, BurnError> {
        let [energy, fresh, burnt, ..] = *state;
        let mass = fresh + burnt;
        let (stuff, part) = self.mixed(fresh, burnt);
        let t = stuff.warm_with(energy / mass)?;
        Ok(Source {
            pressure: mass * stuff.r * t / self.of.crank.volume(angle),
            t,
            stuff,
            part,
        })
    }

    /// The gas of `lump` at `pressure`; `None` when there is as good as none.
    fn lump(
        &self,
        pressure: f64,
        lump: [f64; 3],
        inside: f64,
    ) -> Result<Option<Source>, BurnError> {
        let [fresh, burnt, holds] = lump;
        let mass = fresh + burnt;
        if mass <= NONE * inside {
            return Ok(None);
        }
        let (stuff, part) = self.mixed(fresh, burnt);
        let t = stuff.warm_holding(holds / mass)?;
        Ok(Some(Source {
            pressure,
            t,
            stuff,
            part,
        }))
    }

    /// The change with the angle.
    fn change(&self, angle: f64, state: &State) -> Result<State, BurnError> {
        let own = self.inside(angle, state)?;
        let (of, crank) = (self.of, &self.of.crank);
        let volume = crank.volume(angle);
        let mass = state[1] + state[2];
        let mut out = [0.0; 12];
        // What goes in is above 0; `at` is where the pipe keeps its gas.
        let mut moves = |flow: f64, from: &Source, at: Option<usize>| {
            let holds = flow * from.stuff.enthalpy(from.t);
            let parts = [flow * (1.0 - from.part), flow * from.part];
            out[0] += holds;
            out[1] += parts[0];
            out[2] += parts[1];
            match at {
                Some(i) => {
                    out[i] -= parts[0];
                    out[i + 1] -= parts[1];
                    out[i + 2] -= holds;
                }
                None => out[11] += flow,
            }
        };
        let b = &self.breathing;
        let intake = b.intake.area(angle);
        if intake > 0.0 {
            if own.pressure > b.pressure {
                moves(-own.pours(intake, b.pressure), &own, Some(5));
            } else {
                let waits = self.lump(b.pressure, [state[5], state[6], state[7]], mass)?;
                let at = waits.as_ref().map(|_| 5);
                let from = waits.unwrap_or(Source {
                    pressure: b.pressure,
                    t: b.temperature,
                    stuff: of.charge.fresh,
                    part: 0.0,
                });
                moves(from.pours(intake, own.pressure), &from, at);
            }
        }
        let exhaust = b.exhaust.area(angle);
        if exhaust > 0.0 {
            if own.pressure > b.behind {
                moves(-own.pours(exhaust, b.behind), &own, Some(8));
            } else {
                let left = self.lump(b.behind, [state[8], state[9], state[10]], mass)?;
                // Nothing left yet: gas as in the cylinder.
                let from = left.unwrap_or(Source {
                    pressure: b.behind,
                    ..own
                });
                moves(from.pours(exhaust, own.pressure), &from, Some(8));
            }
        }
        // So far by the second.
        let mut out = out.map(|v| v / of.speed);
        let work = own.pressure * crank.slope(angle);
        let heat = match of.walls {
            None => 0.0,
            Some(w) => {
                let gas = [own.pressure, own.t, volume];
                let film = w.film(crank, of.speed, gas, Doing::Changed);
                film * w.takes(crank, volume, own.t) / of.speed
            }
        };
        out[0] -= work + heat;
        out[3] = work;
        out[4] = heat;
        Ok(out)
    }

    /// Into how many parts a step has to be cut.
    fn parts(&self, angle: f64, step: f64, own: &Source) -> usize {
        let b = &self.breathing;
        let mid = angle + 0.5 * step;
        let area = b.intake.area(mid) + b.exhaust.area(mid);
        let gas = [own.t, own.stuff.r, own.stuff.heats(own.t)];
        let fast = evens(area, gas, self.of.crank.volume(mid)) * step / self.of.speed;
        fast.clamp(1.0, MOST_PARTS).ceil() as usize
    }
}

/// From the opening of the exhaust to the closing of the intake.
pub(super) fn change(
    of: &Cylinder,
    breathing: Breathing,
    held: Held,
    back: Lump,
    course: &mut Vec<Point>,
    go: &dyn Fn() -> bool,
) -> Result<Changed, BurnError> {
    let open = Open { of, breathing };
    let [intake, exhaust] = [&breathing.intake, &breathing.exhaust];
    let (from, to) = (exhaust.opens, intake.closes);
    let mut state: State = [0.0; 12];
    state[..3].copy_from_slice(&[held.energy, held.fresh, held.burnt]);
    state[5..8].copy_from_slice(&[back.fresh, back.burnt, back.holds]);
    for w in angles(from, to, of.step, &[TAU, intake.opens, exhaust.closes]).windows(2) {
        if !go() {
            return Err(BurnError::Stopped);
        }
        let own = open.inside(w[0], &state)?;
        let parts = open.parts(w[0], w[1] - w[0], &own);
        let step = (w[1] - w[0]) / parts as f64;
        for i in 0..parts {
            let at = w[0] + i as f64 * step;
            state = stepped(at, step, &state, |a, s| open.change(a, s))?;
        }
        let own = open.inside(w[1], &state)?;
        let volume = of.crank.volume(w[1]);
        let gas = [own.pressure, own.t, volume];
        course.push(Point {
            angle: w[1],
            volume,
            pressure: own.pressure,
            mean: own.t,
            fresh: None,
            burnt: None,
            share: own.part,
            film: (of.walls).map_or(0.0, |w| w.film(&of.crank, of.speed, gas, Doing::Changed)),
            mass: state[1] + state[2],
            nitric: None,
        });
    }
    let lump = |i: usize| Lump {
        fresh: state[i],
        burnt: state[i + 1],
        holds: state[i + 2],
    };
    Ok(Changed {
        held: Held {
            energy: state[0],
            fresh: state[1],
            burnt: state[2],
        },
        work: state[3],
        to_walls: state[4],
        back: lump(5),
        out: lump(8),
        taken: state[11],
    })
}
