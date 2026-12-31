// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a response case as the document keeps them
//! (docs/design/response-cases.md).

use serde::{Deserialize, Serialize};

/// The largest value of a field and where it is (mm).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Peak {
    pub value: f64,
    pub at: [f64; 3],
}

/// A motion of the full equations, with its damping.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DampedMotion {
    /// Hz; 0 for one that only creeps back.
    pub frequency: f64,
    /// How fast it dies out, 1/s: `exp(-rate t)` of it is left.
    pub rate: f64,
}

impl DampedMotion {
    /// The share of the critical damping.
    pub fn ratio(&self) -> f64 {
        let whole = self.rate.hypot(std::f64::consts::TAU * self.frequency);
        if whole > 0.0 {
            self.rate / whole
        } else {
            0.0
        }
    }
}

/// The boxes round a part at rest and with every place at its farthest to
/// each side: lowest and highest corner, mm.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Room {
    pub still: [[f64; 3]; 2],
    pub swinging: [[f64; 3]; 2],
}

impl Room {
    /// How much more it needs along `axis` than at rest, below and above.
    pub fn more(&self, axis: usize) -> [f64; 2] {
        let [low, high] = [0, 1].map(|side| self.swinging[side][axis] - self.still[side][axis]);
        [-low, high]
    }
}

/// Largest values: over a swing and all frequencies, over the time, by the
/// spectrum, or for random vibration the root of the mean square.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ResponseValues {
    /// Hz, of the natural motions taken.
    pub frequencies: Vec<f64>,
    /// The part of the load at rest, or of the mass, that they take.
    pub taken: f64,
    /// The highest of them over the highest frequency of the shaking.
    pub reach: f64,
    /// Are they enough for the shaking?
    pub enough: bool,
    /// kg.
    pub mass: f64,
    /// mm, from where it is held.
    pub displacement: Peak,
    /// MPa.
    pub von_mises: Peak,
    /// g, as a sensor on the part feels it.
    pub acceleration: Peak,
    /// Is a value stayed within only 68 % of the time?
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_rms: bool,
    /// Hz or s: where the largest displacement comes; absent: at no one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worst: Option<f64>,
    /// The node that moves most over the frequency (Hz) or the time (s): mm,
    /// for random vibration mm²/Hz. Empty for a spectrum.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chart: Vec<[f64; 2]>,
    /// What is left of the equations of the natural motions, relative.
    pub remainder: f64,
    /// Worked out by the full equations; the natural motions are said beside
    /// it and do not count for the values.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full: bool,
    /// The motions of the full equations within the shaking.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub damped: Vec<DampedMotion>,
    /// Of the place that moves most: the natural motions (Hz) with the part of
    /// its motion each brings, the largest first. All motions and what follows
    /// at rest add up to 1; one below 0 holds against the others.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub brings: Vec<[f64; 2]>,
    /// Of a harmonic response: the room it needs, seen from where its
    /// displacements are seen from. Absent: computed before it was asked for,
    /// or shaken in another way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<Room>,
}
