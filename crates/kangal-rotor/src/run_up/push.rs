// SPDX-License-Identifier: AGPL-3.0-or-later
//! What drives a rotor on its way: masses off the axis, a blow, a base that
//! is shaken.

use super::schedule::Moment;
use super::Passage;
use crate::{Rotor, RotorError, Unbalance};
use std::f64::consts::PI;

/// A force across the shaft that comes and goes as half a sine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    pub station: usize,
    pub force: f64,
    /// From `x` towards `y`, radians.
    pub angle: f64,
    pub start: f64,
    pub length: f64,
}

/// What the bearings stand on moves across the shaft: its acceleration is a
/// sine of so many half waves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaken {
    pub acceleration: f64,
    pub angle: f64,
    pub start: f64,
    /// Of one half wave.
    pub length: f64,
    pub half_waves: u32,
}

/// Half waves of a sine: `length` each, `count` of them from `start` on.
fn wave(time: f64, start: f64, length: f64, count: u32) -> f64 {
    let since = (time - start) / length;
    if (0.0..=f64::from(count)).contains(&since) {
        (PI * since).sin()
    } else {
        0.0
    }
}

pub(super) struct Pushed {
    unbalances: Vec<Unbalance>,
    blow: Option<Blow>,
    pub shaken: Option<Shaken>,
}

impl Pushed {
    pub fn of(rotor: &Rotor, passage: &Passage) -> Result<Pushed, RotorError> {
        let sound = |u: &Unbalance| u.moment.is_finite() && u.angle.is_finite();
        if !passage.unbalances.iter().all(sound) {
            return Err(RotorError::BadValue("an unbalance"));
        }
        if let Some(b) = passage.blow {
            if b.station >= rotor.stations.len() {
                return Err(RotorError::NoSuchStation(b.station));
            }
            let sound = [b.force, b.angle, b.start].iter().all(|v| v.is_finite());
            if !(sound && b.length > 0.0 && b.length.is_finite()) {
                return Err(RotorError::BadValue("the blow"));
            }
        }
        if let Some(s) = passage.shaken {
            let sound = [s.acceleration, s.angle, s.start];
            let sound = sound.iter().all(|v| v.is_finite()) && s.half_waves > 0;
            if !(sound && s.length > 0.0 && s.length.is_finite()) {
                return Err(RotorError::BadValue("the shaking of the base"));
            }
        }
        Ok(Pushed {
            unbalances: passage.unbalances.to_vec(),
            blow: passage.blow,
            shaken: passage.shaken,
        })
    }

    /// The shortest half wave in it.
    pub fn shortest(&self) -> Option<f64> {
        let blow = self.blow.map(|b| b.length);
        let all = blow.into_iter().chain(self.shaken.map(|s| s.length));
        all.min_by(f64::total_cmp)
    }

    /// The forces at stations in `x` and `y`, without those of the base.
    pub fn forces(&self, m: Moment) -> impl Iterator<Item = (usize, [f64; 2])> + '_ {
        let off = self.unbalances.iter().map(move |u| {
            let (sin, cos) = (m.angle + u.angle).sin_cos();
            let (out, back) = (u.moment * m.speed * m.speed, u.moment * m.gain);
            (u.station, [out * cos + back * sin, out * sin - back * cos])
        });
        let blow = self.blow.iter().map(move |b| {
            let size = b.force * wave(m.time, b.start, b.length, 1);
            let (sin, cos) = b.angle.sin_cos();
            (b.station, [size * cos, size * sin])
        });
        off.chain(blow)
    }

    /// The acceleration of the base in `x` and `y`.
    pub fn base(&self, m: Moment) -> [f64; 2] {
        self.shaken.map_or([0.0; 2], |s| {
            let size = s.acceleration * wave(m.time, s.start, s.length, s.half_waves);
            let (sin, cos) = s.angle.sin_cos();
            [size * cos, size * sin]
        })
    }

    /// The swinging part of the unbalance at an even speed: what goes with
    /// the cosine and with the sine of the turning.
    pub fn turning(&self, speed: f64) -> impl Iterator<Item = (usize, [[f64; 2]; 2])> + '_ {
        self.unbalances.iter().map(move |u| {
            let size = u.moment * speed * speed;
            let (sin, cos) = u.angle.sin_cos();
            // x = cos(f + a), y = sin(f + a).
            let x = [size * cos, -size * sin];
            let y = [size * sin, size * cos];
            (u.station, [x, y])
        })
    }
}
