// SPDX-License-Identifier: AGPL-3.0-or-later
//! What came of the air of a room, as the document keeps it (docs/design/air-of-rooms.md).
//! SI units; temperatures in °C, parts from 0 to 1.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AirValues {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub age: Option<AirAge>,
    /// Water that settles on the walls, kg/s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dew: Option<f64>,
    /// The highest relative humidity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wettest: Option<f64>,
    /// How people feel, by height above the floor.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub felt: Vec<AirFelt>,
    /// The part of the air up to 1.8 m in which more than a tenth of them is not content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poor: Option<f64>,
}

/// How long ago the air came in, s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AirAge {
    pub mean: f64,
    /// Of the air that leaves.
    pub leaves: f64,
    pub oldest: f64,
    /// mm.
    pub oldest_at: [f64; 3],
    /// All air is changed in this time.
    pub changes_in: f64,
    /// The least time that needs over that: 1 of a plug, 0.5 of stirred air.
    pub worth: f64,
}

/// Means over the air at one height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AirFelt {
    /// m.
    pub height: f64,
    pub air: f64,
    /// m/s.
    pub speed: f64,
    pub humidity: f64,
    /// -3 cold to 3 hot.
    pub vote: f64,
    /// Of a hundred people.
    pub dissatisfied: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draught: Option<f64>,
}

impl AirValues {
    /// The vote farthest from none.
    pub fn worst_vote(&self) -> Option<f64> {
        let all = self.felt.iter().map(|f| f.vote);
        all.max_by(|a, b| a.abs().total_cmp(&b.abs()))
    }

    /// The most troubled by a draught, of a hundred.
    pub fn worst_draught(&self) -> Option<f64> {
        self.felt.iter().filter_map(|f| f.draught).reduce(f64::max)
    }
}
