// SPDX-License-Identifier: AGPL-3.0-or-later
//! Computations of plugins a part keeps (docs/design/plugin-computations.md):
//! numbers, tables and charts that came of a plugin's command and of the
//! values of its dialog, without a feature. They need no plugin to be read;
//! with it, its dialog opens on them again.

mod keep;
#[cfg(test)]
mod tests;

use crate::params::ParamId;
use crate::plugin_result::PluginResult;
use crate::units::Quantity;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// For a file: nothing was ever kept.
pub(crate) fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// One computation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Computation {
    /// From 1, never given twice in a part; 0: not kept yet.
    pub id: u64,
    /// The name the user gave it.
    pub name: String,
    /// The command it came of, with the rows of its dialog. It made no
    /// feature.
    pub of: PluginResult,
    /// Its results are parameters of the part, for formulas to read.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub as_parameters: bool,
    pub shown: Shown,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// What a script showed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub results: Vec<Computed>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<ShownTable>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub charts: Vec<ShownChart>,
}

/// A number with its name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Computed {
    #[serde(flatten)]
    pub head: Head,
    /// In the unit its quantity is held in.
    pub value: f64,
    /// The parameter that holds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter: Option<ParamId>,
}

/// A name with what its numbers measure.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub name: String,
    /// The name of the quantity ([`Quantity::key`]); empty: plain numbers.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quantity: String,
}

impl Head {
    /// One this version does not know is a plain number.
    pub fn quantity(&self) -> Quantity {
        Quantity::from_key(&self.quantity).unwrap_or(Quantity::Real)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShownTable {
    pub name: String,
    pub heads: Vec<Head>,
    /// As many cells as there are heads.
    pub rows: Vec<Vec<ShownCell>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ShownCell {
    Number(f64),
    Text(String),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShownChart {
    pub name: String,
    pub x: ShownAxis,
    pub y: ShownAxis,
    pub lines: Vec<ShownLine>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShownAxis {
    #[serde(flatten)]
    pub head: Head,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub logarithmic: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShownLine {
    pub name: String,
    pub points: Vec<[f64; 2]>,
}

impl Shown {
    pub fn is_empty(&self) -> bool {
        self.results.is_empty() && self.tables.is_empty() && self.charts.is_empty()
    }

    /// The number called `name`.
    pub fn result(&self, name: &str) -> Option<f64> {
        let own = self.results.iter().find(|r| r.head.name == name);
        own.map(|r| r.value)
    }
}
