// SPDX-License-Identifier: AGPL-3.0-or-later
//! What came out of following the liquid.

use crate::walls::Scores;
use glam::DVec3;

/// A parcel at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// The same in all moments, and rising within one.
    pub id: u32,
    pub at: DVec3,
    pub velocity: DVec3,
    /// Pa.
    pub pressure: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub time: f64,
    pub parcels: Vec<Seen>,
}

/// A point of the curves over the time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    pub time: f64,
    pub parcels: usize,
    /// kg that is there.
    pub mass: f64,
    /// kg that came in through each inflow so far.
    pub came: Vec<f64>,
    /// kg that left so far: out of the room, then through outlet 1, 2, ...
    pub left: Vec<f64>,
    /// J, of the motion.
    pub energy: f64,
    /// The middle of its mass.
    pub centre: DVec3,
    /// How far up the highest parcel is, m along the way against the weight.
    pub highest: f64,
    /// The fastest parcel, m/s.
    pub fastest: f64,
    /// By wall: force and moment about the origin (of one that turns: about its
    /// axis point), the mean since the last sample, N and N·m.
    pub walls: Vec<[DVec3; 2]>,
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
    /// kg of a parcel.
    pub parcel: f64,
    /// The sound it was given, m/s: a flow faster than a fifth of it is
    /// squeezed too much to be trusted.
    pub sound: f64,
    /// The largest change of density in the kept moments, as a part.
    pub squeezed: f64,
}
