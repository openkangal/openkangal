// SPDX-License-Identifier: AGPL-3.0-or-later
//! What two fluids did.

use super::facets::Facet;
use crate::Place;
use glam::DVec3;

/// The flow over its time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TwoFlow {
    pub samples: Vec<Sample>,
    pub moments: Vec<Moment>,
    /// The pressure on each piece of the boundary, Pa over that around: the highest of all
    /// times, and the mean.
    pub hardest: Vec<f64>,
    pub mean: Vec<f64>,
    /// Of the points of the curves the one with the largest force on all walls.
    pub strongest: Moment,
    pub steps: usize,
    /// Of the volume of liquid, what came or went unaccounted for, as a part of the largest
    /// there was.
    pub lost: f64,
    /// How far the share of a cell got below nothing or above all.
    pub beyond: f64,
}

/// A point of the curves over the time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    /// s
    pub time: f64,
    /// m³ of liquid in the room.
    pub liquid: f64,
    /// m; zero without liquid.
    pub middle: DVec3,
    /// The highest place of the surface against the weight, m; `None` without a surface.
    pub highest: Option<f64>,
    /// m/s, in the liquid.
    pub fastest: f64,
    /// Of each pocket of gas that is shut in its volume, m³, and its pressure, Pa over that
    /// around; none are told of when they keep their volume.
    pub pockets: Vec<[f64; 2]>,
    /// By place of the boundary, in order.
    pub pushes: Vec<Push>,
}

/// What the fluids do to a place of the boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    pub place: Place,
    /// N, by pressure over that around and by friction.
    pub force: DVec3,
    /// N m, about the zero of the drawing.
    pub moment: DVec3,
    /// m³/s of liquid and of gas that leave here.
    pub liquid: f64,
    pub gas: f64,
}

/// A picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moment {
    /// s
    pub time: f64,
    /// By cell.
    pub share: Vec<f32>,
    pub velocity: Vec<[f32; 3]>,
    /// Pa over that around, by cell.
    pub inside: Vec<f32>,
    /// The same by piece of the boundary, and the pull along it, Pa.
    pub pressure: Vec<f32>,
    pub shear: Vec<[f32; 3]>,
    pub surface: Vec<Facet>,
}
