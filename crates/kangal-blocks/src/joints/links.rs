// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stores, holds, drives and links joints without a switch in it.

use crate::part::{Domain, Now, Part, Store};
use crate::BlockError;

/// An inertia, a mass or a heat store.
pub struct Stored {
    joints: [Domain; 1],
    store: Store,
}

impl Stored {
    /// kg m2, kg or J/K; rad/s, m/s or K at the start.
    pub fn new(of: Domain, size: f64, start: f64) -> Stored {
        Stored {
            joints: [of],
            store: Store { size, start },
        }
    }
}

impl Part for Stored {
    fn joints(&self) -> &[Domain] {
        &self.joints
    }

    fn store(&self, _joint: usize) -> Option<Store> {
        Some(self.store)
    }
}

/// A point that never moves.
pub struct Ground(pub [Domain; 1]);

impl Part for Ground {
    fn joints(&self) -> &[Domain] {
        &self.0
    }

    fn is_ground(&self) -> bool {
        true
    }
}

/// Puts its input into the joint: a torque, a force, heat.
pub struct Push(pub [Domain; 1]);

impl Part for Push {
    fn inputs(&self) -> usize {
        1
    }

    fn joints(&self) -> &[Domain] {
        &self.0
    }

    fn through(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.inputs[0];
    }
}

/// Gives the joint the speed or temperature of its input and `plus`,
/// whatever that takes.
pub struct Speed {
    pub of: [Domain; 1],
    pub plus: f64,
}

impl Part for Speed {
    fn inputs(&self) -> usize {
        1
    }

    fn joints(&self) -> &[Domain] {
        &self.of
    }

    fn drives(&self, now: &Now) -> Option<f64> {
        Some(now.inputs[0] + self.plus)
    }
}

/// Tells the speed or temperature of a joint and `plus`, and what that has
/// added up to since the start: the angle or the way.
pub struct Meter {
    pub of: [Domain; 1],
    pub plus: f64,
    pub start: f64,
}

impl Part for Meter {
    fn outputs(&self) -> usize {
        2
    }

    fn joints(&self) -> &[Domain] {
        &self.of
    }

    fn states(&self) -> Vec<f64> {
        vec![self.start]
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        // A temperature adds up to nothing.
        out[0] = match self.of[0] {
            Domain::Warm => 0.0,
            _ => now.speeds[0],
        };
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out.copy_from_slice(&[now.speeds[0] + self.plus, now.states[0]]);
    }
}

/// Pulls its joints together the more they went apart. Gives what it pulls
/// with, and how far it is stretched.
pub struct Spring {
    pub of: [Domain; 2],
    pub stiffness: f64,
    pub stretched: f64,
}

impl Part for Spring {
    fn outputs(&self) -> usize {
        2
    }

    fn joints(&self) -> &[Domain] {
        &self.of
    }

    fn states(&self) -> Vec<f64> {
        vec![self.stretched]
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.speeds[0] - now.speeds[1];
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out.copy_from_slice(&[self.stiffness * now.states[0], now.states[0]]);
    }

    fn through(&self, now: &Now, out: &mut [f64]) {
        let pull = self.stiffness * now.states[0];
        out.copy_from_slice(&[-pull, pull]);
    }
}

/// Holds back by so much for each unit of speed between its joints; between
/// temperatures it is a wall or a film that lets heat through. Gives what
/// goes through it.
pub struct Damper {
    pub of: [Domain; 2],
    pub size: f64,
}

impl Part for Damper {
    fn outputs(&self) -> usize {
        1
    }

    fn joints(&self) -> &[Domain] {
        &self.of
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = self.size * (now.speeds[0] - now.speeds[1]);
    }

    fn through(&self, now: &Now, out: &mut [f64]) {
        let own = self.size * (now.speeds[0] - now.speeds[1]);
        out.copy_from_slice(&[-own, own]);
    }
}

/// W/(m2 K4), CODATA 2018.
const RADIATION: f64 = 5.670_374_419e-8;

/// Heat by radiation between two temperatures in K. Gives it.
pub struct Path {
    /// Area times emissivity, m2.
    pub area: f64,
}

impl Path {
    fn heat(&self, now: &Now) -> f64 {
        RADIATION * self.area * (now.speeds[0].powi(4) - now.speeds[1].powi(4))
    }
}

impl Part for Path {
    fn outputs(&self) -> usize {
        1
    }

    fn joints(&self) -> &[Domain] {
        const BOTH: [Domain; 2] = [Domain::Warm; 2];
        &BOTH
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = self.heat(now);
    }

    fn through(&self, now: &Now, out: &mut [f64]) {
        let own = self.heat(now);
        out.copy_from_slice(&[-own, own]);
    }
}

/// Gears, a belt, a lever, a rack: without loss, the first joint always so
/// many times as fast as the second.
pub struct Ratio {
    of: [Domain; 2],
    ratio: f64,
}

impl Ratio {
    pub fn gear(ratio: f64) -> Ratio {
        Ratio {
            of: [Domain::Turning; 2],
            ratio,
        }
    }

    pub fn lever(ratio: f64) -> Ratio {
        Ratio {
            of: [Domain::Sliding; 2],
            ratio,
        }
    }

    /// The first joint turns, the second slides: `way` m for a rad.
    pub fn rack(way: f64) -> Result<Ratio, BlockError> {
        match way != 0.0 && way.is_finite() {
            true => Ok(Ratio {
                of: [Domain::Turning, Domain::Sliding],
                ratio: 1.0 / way,
            }),
            false => BlockError::drawn("a rack moves on by more than 0 for a turn"),
        }
    }
}

impl Part for Ratio {
    fn joints(&self) -> &[Domain] {
        &self.of
    }

    fn ratio(&self) -> Option<f64> {
        Some(self.ratio)
    }
}
