// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a fatigue case as the document keeps them
//! (docs/design/study-kinds.md, "Fatigue").

use serde::{Deserialize, Serialize};

/// Lives and safeties are never larger in pictures, tables and files: an
/// endless life has no number.
pub const LONGEST: f64 = 1e12;
pub const SAFEST: f64 = 100.0;

/// Of the worst place of the part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FatigueValues {
    /// Repeats of the loading until it cracks; absent: endless.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life: Option<f64>,
    /// The share of the life used after the wanted repeats; failure at 1.
    pub damage: f64,
    /// The factor on the loads at which the wanted life is just reached.
    pub safety: f64,
    /// Where the safety is smallest, mm, on the part as designed.
    pub at: [f64; 3],
    /// The lives with stresses larger and smaller by the estimated error of
    /// the static case; absent: endless, or the error is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortest: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub longest: Option<f64>,
    /// The error of the stresses decides whether the part holds.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub uncertain: bool,
    /// The life at this place with so many times the loads: `[times, life]`
    /// by rising times, without those that are endless.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub over_load: Vec<[f64; 2]>,
    /// Of a load spectrum or a history: the cycles counted here, the largest
    /// range first; those near each other in one row when there are many.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cycles: Vec<CycleCount>,
    /// The most the direction of the largest pull turns where the safety is
    /// small, radians; absent: with these loads it cannot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turns: Option<f64>,
    /// °C here, when temperatures by place go in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
}

/// Cycles of one size in one repeat of the loading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CycleCount {
    /// Of the stress that is counted, MPa.
    pub range: f64,
    pub mean: f64,
    pub count: f64,
    /// The share of the damage they do, 0 to 1; absent by local strains.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<f64>,
}
