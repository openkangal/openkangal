// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a flow went over time, as the document keeps it (docs/design/flow-over-time.md).

use serde::{Deserialize, Serialize};

/// A number once the start of a flow over time is forgotten: its mean, half the way
/// between its extremes, and how often it swings, Hz.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FlowSwing {
    pub mean: f64,
    pub half: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beats: Option<f64>,
}

/// How a flow went over time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FlowCourse {
    /// The force on the walls along X, Y and Z, N.
    pub force: [FlowSwing; 3],
    /// Of steps evenly picked: the time, s, the force, N, and the loss of total
    /// pressure from the first inlet to the first opening, Pa.
    pub history: Vec<[f64; 5]>,
    /// The time of each picture, s.
    pub moments: Vec<f64>,
    /// The pictures before those of the moments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub averages: Vec<FlowAverage>,
    /// When the means begin, s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<f64>,
    /// How far the means of the force may be off, N, because the course is no longer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doubt: Option<[f64; 3]>,
    /// Of steps that were found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<FlowSteps>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<FlowPlace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spectrum: Option<FlowSpectrum>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise: Option<FlowHeard>,
}

/// What a picture of the whole course shows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FlowAverage {
    /// The mean flow.
    Mean,
    /// How far the pressure goes up and down (root of the mean square).
    Swing,
    /// How far it does at this frequency, Hz.
    Tone(f64),
}

/// Steps in time that were found from their error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FlowSteps {
    pub taken: u32,
    /// Computed again with a shorter one.
    pub thrown: u32,
    /// s.
    pub shortest: f64,
    pub longest: f64,
}

/// What was followed at one place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FlowPlace {
    /// mm.
    pub at: [f64; 3],
    /// Pa.
    pub pressure: FlowSwing,
    /// m/s.
    pub speed: FlowSwing,
}

/// How strongly the numbers swing at each frequency.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FlowSpectrum {
    /// Of a line, Hz.
    pub width: f64,
    /// The part by which each value may be off.
    pub doubt: f64,
    /// The frequency, Hz, the force along X, Y and Z, N²/Hz, and the pressure at the place
    /// that is followed, Pa²/Hz: 0 without one.
    pub lines: Vec<[f64; 5]>,
    /// The strongest tone in the force along X, Y or Z: its frequency, Hz, and the root of the
    /// mean square, N.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<[f64; 2]>,
}

/// What is heard far away, dB over 20 µPa.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FlowHeard {
    /// m.
    pub far: f64,
    pub level: f64,
    /// Of the strongest tone alone: its frequency, Hz, and its level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<[f64; 2]>,
    /// Of the power given off all around, dB over 1 pW.
    pub power: f64,
    /// It holds up to this frequency, Hz: beyond, the body is not small beside the wave.
    pub holds_to: f64,
}
