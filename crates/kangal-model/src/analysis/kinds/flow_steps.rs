// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the steps of a flow over time are chosen, and who hears what it does to a body
//! (docs/design/flow-over-time.md).

use serde::{Deserialize, Serialize};

/// How long the steps in time are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlowPace {
    /// All alike.
    #[default]
    Even,
    /// Each as long as this error of it allows.
    Rough,
    Usual,
    Careful,
}

impl FlowPace {
    pub const ALL: [FlowPace; 4] = [
        FlowPace::Even,
        FlowPace::Rough,
        FlowPace::Usual,
        FlowPace::Careful,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "ana_flow_pace_even",
        "ana_flow_pace_rough",
        "ana_flow_pace_usual",
        "ana_flow_pace_careful",
    ];

    /// What one step may do wrong, over the speed of the flow; `None`: steps are alike.
    pub fn error(self) -> Option<f64> {
        match self {
            FlowPace::Even => None,
            FlowPace::Rough => Some(1e-3),
            FlowPace::Usual => Some(3e-4),
            FlowPace::Careful => Some(1e-4),
        }
    }
}

/// Somebody far away who hears the force that swings on a body.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowListener {
    /// mm.
    pub at: [f64; 3],
    /// Speed of sound in the fluid, m/s.
    pub sound: f64,
    /// Only a slice of a long body is computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slice: Option<FlowSlice>,
}

/// All in mm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowSlice {
    /// Of what is computed.
    pub width: f64,
    /// Of the real body.
    pub long: f64,
    /// Eddies go alike over this width.
    pub alike: f64,
}

impl FlowListener {
    pub const USUAL: FlowListener = FlowListener {
        at: [0.0, 0.0, 1000.0],
        sound: 343.0,
        slice: None,
    };

    pub(super) fn is_usable(&self) -> bool {
        let above = |v: f64| v.is_finite() && v > 0.0;
        self.at.iter().all(|v| v.is_finite())
            && above(self.sound)
            && (self.slice).is_none_or(|s| [s.width, s.long, s.alike].into_iter().all(above))
    }
}

impl FlowSlice {
    pub const USUAL: FlowSlice = FlowSlice {
        width: 10.0,
        long: 100.0,
        alike: 30.0,
    };
}
