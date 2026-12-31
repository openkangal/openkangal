// SPDX-License-Identifier: AGPL-3.0-or-later
//! What came out of following the grains.

use super::{Blows, Broken, Work};
use crate::walls::Scores;
use glam::{DQuat, DVec3};

/// A grain at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// The same in all moments, and rising within one.
    pub id: u32,
    pub kind: u32,
    pub mark: u32,
    pub size: f64,
    pub at: DVec3,
    pub turn: DQuat,
    pub velocity: DVec3,
    /// How hard it is pressed from all sides together, N.
    pub press: f64,
    /// °C.
    pub temperature: f64,
    pub is_broken: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub time: f64,
    pub grains: Vec<Seen>,
    /// By wall: how far one that swings is turned, rad; 0 for the others.
    pub turned: Vec<f64>,
}

/// A point of the curves over the time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    pub time: f64,
    /// What is there.
    pub grains: usize,
    /// kg.
    pub mass: f64,
    /// kg that came in through each inflow so far.
    pub came: Vec<f64>,
    /// kg that left so far: out of the room, then through outlet 1, 2, ...
    pub left: Vec<f64>,
    /// J, of the motion.
    pub energy: f64,
    /// By wall: force and moment about the origin (of one that turns: about its
    /// axis point), the mean since the last sample, N and N·m.
    pub walls: Vec<[DVec3; 2]>,
    /// °C, the mean by what the grains hold; `None` where heat is not followed
    /// or nothing is there.
    pub temperature: Option<f64>,
    /// m³ of water on the grains and between them.
    pub water: f64,
    /// By wall, rad, as in [`Frame`].
    pub turned: Vec<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub frames: Vec<Frame>,
    pub samples: Vec<Sample>,
    /// By wall: the mean from the time measured from, and the time between two
    /// samples in which it was pushed hardest.
    pub mean: Vec<Scores>,
    pub hardest: Vec<Scores>,
    /// s.
    pub step: f64,
    pub steps: usize,
    /// The largest overlap of all, as a part of the radius.
    pub deepest: f64,
    /// kg that should have come in through each inflow.
    pub wanted: Vec<f64>,
    /// The blows from the time measured from on, by who met whom.
    pub blows: Vec<Blows>,
    /// Where the work went; not told when bonds take part of it.
    pub work: Option<Work>,
    pub broken: Vec<Broken>,
    /// kg of the grains that were there or came: what `broken` is a part of.
    pub whole: f64,
    /// So many bonds snapped.
    pub snapped: usize,
    /// The heat alone went on up to this time, s; `None`: it was not asked
    /// for, or the grains still moved.
    pub later: Option<f64>,
}

impl Outcome {
    /// kg/s that left through `outlet` (0: out of the room) between two times,
    /// by the samples in between.
    pub fn flow(&self, outlet: usize, from: f64, to: f64) -> Option<f64> {
        let own = self
            .samples
            .iter()
            .filter(|s| s.time >= from && s.time <= to);
        let own: Vec<[f64; 2]> = own
            .filter_map(|s| Some([s.time, *s.left.get(outlet)?]))
            .collect();
        slope(&own)
    }

    /// The torque about the axis of wall `wall`, N·m, the mean from a time on:
    /// what the grains take from what drives it.
    pub fn torque(&self, wall: usize, axis: DVec3, from: f64) -> f64 {
        let own = self.samples.iter().filter(|s| s.time >= from);
        let all: Vec<f64> = own.map(|s| -s.walls[wall][1].dot(axis)).collect();
        all.iter().sum::<f64>() / all.len().max(1) as f64
    }
}

/// The straight line through points that is off them the least.
fn slope(points: &[[f64; 2]]) -> Option<f64> {
    let n = points.len() as f64;
    let mean = |k: usize| points.iter().map(|p| p[k]).sum::<f64>() / n;
    let (x, y) = (mean(0), mean(1));
    let own: f64 = points.iter().map(|p| (p[0] - x).powi(2)).sum();
    let both: f64 = points.iter().map(|p| (p[0] - x) * (p[1] - y)).sum();
    (own > 0.0).then(|| both / own)
}
