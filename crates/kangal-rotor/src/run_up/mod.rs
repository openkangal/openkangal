// SPDX-License-Identifier: AGPL-3.0-or-later
//! A rotor whose speed changes: how far it swings on the way through a
//! critical speed, and what a blow or a shaken base does to it while it runs
//! (docs/design/rotor-dynamics.md, "Running up"; F. M. Lewis, Vibration
//! During Acceleration Through a Critical Speed, Transactions of the ASME 54,
//! 1932).
//!
//! A mass `U` off the axis at the angle `f(t)` pulls with `U f'²` outwards
//! and `U f''` against the turning. The motion is followed in the lowest
//! modes at rest, with all of the turning, the damping and the bearings in
//! them, by the mean acceleration of each step (N. M. Newmark, 1959), which is
//! stable for steps of any length. The torque that speeds the shaft up acts
//! along its own axis, so it does not tilt it.

mod push;
mod reduced;
mod schedule;
mod small;

pub use push::{Blow, Shaken};

use crate::{Rotor, RotorError, Unbalance};
use push::Pushed;
use reduced::Reduced;
use schedule::Schedule;

/// What a rotor goes through.
#[derive(Clone, Copy, Debug)]
pub struct Passage<'a> {
    /// The speed (rad/s, zero or above) at rising times (s), straight between
    /// them. It ends with the last one.
    pub speeds: &'a [[f64; 2]],
    pub unbalances: &'a [Unbalance],
    pub blow: Option<Blow>,
    pub shaken: Option<Shaken>,
    /// The stations whose way is kept.
    pub watched: &'a [usize],
    /// The time is divided into so many parts; of each the largest values are
    /// kept.
    pub kept: usize,
}

/// The largest values in one part of the time.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretch {
    /// Its end.
    pub time: f64,
    pub speed: f64,
    /// How far each watched station is off its place.
    pub swings: Vec<f64>,
    /// What each bearing carries.
    pub forces: Vec<f64>,
}

/// What became of it.
#[derive(Clone, Debug, PartialEq)]
pub struct RunUp {
    pub stretches: Vec<Stretch>,
    /// The largest way of any station, when, and at what speed.
    pub swing: f64,
    pub time: f64,
    pub speed: f64,
    /// Where every station is at that moment, in `x` and `y`.
    pub shape: Vec<[f64; 2]>,
    /// The largest force of each bearing, and the speed it comes at.
    pub forces: Vec<[f64; 2]>,
    pub steps: usize,
    /// So many modes were followed.
    pub modes: usize,
}

/// Steps in one turn at the highest speed: periods are off by 0.1 % at most.
const IN_A_TURN: f64 = 64.0;
/// Steps in a half wave of a blow.
const IN_A_BLOW: f64 = 40.0;
/// More than this takes too long to wait for.
const MOST_STEPS: f64 = 4e6;
/// Between two looks at whether it is to stop.
const LOOK: usize = 4096;

impl Rotor {
    pub fn run_up(
        &self,
        passage: &Passage,
        stopped: &dyn Fn() -> bool,
    ) -> Result<RunUp, RotorError> {
        self.check()?;
        let schedule = Schedule::of(passage.speeds)?;
        let count = self.stations.len();
        let watched = passage.watched.iter().copied();
        let mut stood_on = watched.chain(passage.unbalances.iter().map(|u| u.station));
        if let Some(s) = stood_on.find(|s| *s >= count) {
            return Err(RotorError::NoSuchStation(s));
        }
        if passage.kept == 0 {
            return Err(RotorError::BadValue("the parts of the time that are kept"));
        }
        if self.housing.is_some() && passage.shaken.is_some() {
            // How the ground takes the housing along is not told.
            return Err(RotorError::BadValue("a shaken base under a housing"));
        }
        let pushed = Pushed::of(self, passage)?;
        // What has to be followed: the turning, and the wave of a blow.
        let wave = pushed.shortest();
        let quick = wave.map_or(0.0, |half| std::f64::consts::PI / half);
        let mut own = Reduced::of(self, schedule.highest(), quick)?;
        let turning = schedule.highest().max(own.first());
        let step = (std::f64::consts::TAU / (IN_A_TURN * turning))
            .min(wave.map_or(f64::MAX, |half| half / IN_A_BLOW));
        let needed = (schedule.length() / step).ceil();
        if !(needed <= MOST_STEPS) {
            return Err(RotorError::BadValue(
                "a run of more than 4 million steps, 64 in a turn,",
            ));
        }
        // Each part of the time gets one step at least.
        let steps = (needed as usize).max(passage.kept);
        let step = schedule.length() / steps as f64;
        let mut out = RunUp {
            stretches: Vec::with_capacity(passage.kept),
            swing: 0.0,
            time: schedule.start(),
            speed: schedule.at(schedule.start()).speed,
            shape: vec![[0.0; 2]; count],
            forces: vec![[0.0; 2]; self.bearings.len()],
            steps,
            modes: own.count(),
        };
        own.start(&pushed, schedule.at(schedule.start()))?;
        let blank = |time, speed| Stretch {
            time,
            speed,
            swings: vec![0.0; passage.watched.len()],
            forces: vec![0.0; self.bearings.len()],
        };
        let mut now = blank(out.time, out.speed);
        for i in 1..=steps {
            if i % LOOK == 0 && stopped() {
                return Err(RotorError::Stopped);
            }
            let moment = schedule.at(schedule.start() + step * i as f64);
            own.advance(step, moment, &pushed)?;
            let ways = own.ways();
            let far = |w: &[f64; 2]| w[0].hypot(w[1]);
            for (most, s) in now.swings.iter_mut().zip(passage.watched) {
                *most = kangal_field::larger(*most, far(&ways[*s]));
            }
            let widest = ways.iter().map(far).fold(0.0, kangal_field::larger);
            if !widest.is_finite() {
                return Err(RotorError::NoConvergence);
            }
            if widest > out.swing {
                (out.swing, out.time, out.speed) = (widest, moment.time, moment.speed);
                out.shape.copy_from_slice(ways);
            }
            let carried = own.forces(moment.speed);
            for ((most, all), f) in now.forces.iter_mut().zip(&mut out.forces).zip(carried) {
                *most = kangal_field::larger(*most, f);
                if f > all[0] {
                    *all = [f, moment.speed];
                }
            }
            // The end of a part, by whole numbers so that none is missed.
            if i * passage.kept / steps > (i - 1) * passage.kept / steps {
                (now.time, now.speed) = (moment.time, moment.speed);
                let next = blank(moment.time, moment.speed);
                out.stretches.push(std::mem::replace(&mut now, next));
            }
        }
        Ok(out)
    }
}
