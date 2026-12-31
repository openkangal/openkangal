// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a study of heat as the document keeps them
//! (docs/design/heat.md). Temperatures in °C, heat in W, over time in J.

use super::ItemId;
use crate::units::Quantity;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HeatValues {
    /// °C, and where: over time those of all moments.
    pub highest: f64,
    pub highest_at: [f64; 3],
    pub lowest: f64,
    pub lowest_at: [f64; 3],
    /// The largest heat flux, W/m², and where; absent over time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_flux: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_flux_at: Option<[f64; 3]>,
    /// The heat each load brings in: W, over time J up to the end.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flows: Vec<HeatFlowValue>,
    /// Where a current makes the heat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub electric: Option<ElectricValues>,
    pub quality: HeatQualityValues,
    /// The moments kept, of a study over time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moments: Vec<MomentValue>,
}

impl HeatValues {
    /// Is it of a study over time?
    pub fn is_over_time(&self) -> bool {
        !self.moments.is_empty()
    }

    /// What its heats measure: heat in a second, or over time all of it.
    pub fn measures(&self) -> Quantity {
        if self.is_over_time() {
            Quantity::Energy
        } else {
            Quantity::Power
        }
    }
}

/// What a load brings into the part; negative: it takes heat out.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeatFlowValue {
    /// The load.
    pub item: ItemId,
    pub heat: f64,
}

/// The current in the part: of a study over time, that at its end.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ElectricValues {
    pub terminals: Vec<TerminalValue>,
    /// The heat it makes, W.
    pub power: f64,
    /// A/mm², the largest, and where.
    pub density: f64,
    pub density_at: [f64; 3],
    /// All the heat it made up to the end, J; absent when steady.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TerminalValue {
    /// The load.
    pub item: ItemId,
    /// V, the mean of its faces.
    pub voltage: f64,
    /// A, into the part.
    pub current: f64,
}

/// The coldest and the warmest place at one time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MomentValue {
    /// s.
    pub time: f64,
    pub lowest: f64,
    pub highest: f64,
}

/// What speaks for and against the solution.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HeatQualityValues {
    /// All that goes in, all that goes out, and what the part took up: W,
    /// over time J.
    pub into: f64,
    pub out: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stored: f64,
    /// What is missing between them, as a part of the larger.
    pub balance_error: f64,
    /// The change the last round of the equations still made, K.
    pub remainder: f64,
    /// The estimated error of the flux, as a part of it.
    pub flux_error: f64,
    /// Of faces that see each other: the part of their views the numbers
    /// missed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_error: Option<f64>,
    /// Over time: the largest error of a step, K, and how many steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_error: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<usize>,
    /// The middles of the elements that follow the flux worst, mm.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub critical: Vec<[f64; 3]>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}
