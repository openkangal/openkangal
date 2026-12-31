// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the copies of a pattern may do besides being equal and staying where
//! they are put: sizes that change from copy to copy, and what is done with a
//! copy that misses the part (docs/design/pattern-copies.md).

use super::FeatureId;
use serde::{Deserialize, Serialize};

/// The rules of the copies of a pattern.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CopyRules {
    /// Sizes that are not the original's in every copy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sizes: Vec<Growth>,
    #[serde(default, skip_serializing_if = "OnMiss::is_default")]
    pub on_miss: OnMiss,
}

impl CopyRules {
    pub fn is_default(&self) -> bool {
        *self == CopyRules::default()
    }
}

/// A size that changes from copy to copy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Growth {
    /// The feature that has the size: one of the objects, or its sketch.
    pub feature: FeatureId,
    /// The parameter of the feature (docs/design/parameters.md).
    pub path: String,
    pub way: GrowWay,
    /// Counted along the first direction only: all copies of a column have
    /// one size. Otherwise every copy counts, the first direction first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub columns: bool,
}

/// How a size changes. `k` counts the copies from the original, which is 0.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum GrowWay {
    /// `v0 + k d`, in mm, radians or the number.
    By(f64),
    /// `v0 q^k`.
    Times(f64),
    /// One value for each copy, in their order; the last one holds for all
    /// after it.
    List(Vec<f64>),
    /// A formula of `k`, `n`, `i`, `j` and `v0`.
    Formula(String),
}

/// What is done with a copy that changes nothing of the part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OnMiss {
    /// The feature says how many there are.
    #[default]
    Count,
    /// Every copy that misses, or is only partly there, is named with its
    /// share. This compares each copy with the part and takes longer.
    Name,
    /// Copies that miss are left out.
    Remove,
    /// A copy that misses fails the pattern.
    Fail,
}

impl OnMiss {
    pub const ALL: [OnMiss; 4] = [OnMiss::Count, OnMiss::Name, OnMiss::Remove, OnMiss::Fail];

    pub fn is_default(&self) -> bool {
        *self == OnMiss::default()
    }
}

/// A spacing that grows from one instance to the next.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Stretch {
    /// Every spacing is this many mm longer than the one before.
    By(f64),
    /// Every spacing is this many times the one before.
    Times(f64),
}

impl Stretch {
    /// The way from the first instance to instance `k` for a first spacing `p`.
    pub fn place(self, p: f64, k: u32) -> f64 {
        let n = f64::from(k);
        match self {
            Stretch::By(e) => n * p + e * n * (n - 1.0) / 2.0,
            Stretch::Times(q) if (q - 1.0).abs() < 1e-12 => n * p,
            Stretch::Times(q) => p * (q.powi(k as i32) - 1.0) / (q - 1.0),
        }
    }

    /// Is every one of the `n - 1` spacings more than nothing?
    pub(super) fn positive(self, p: f64, n: u32) -> bool {
        let last = n.saturating_sub(2);
        let end = match self {
            Stretch::By(e) => p + e * f64::from(last),
            Stretch::Times(q) if q > 0.0 => p * q.powi(last as i32),
            Stretch::Times(_) => return false,
        };
        // Such a row rises or falls all the way: its two ends tell.
        end.is_finite() && end > 0.0 && p > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacings_that_grow_give_the_places_worked_out_by_hand() {
        let by: Vec<f64> = (0..5).map(|k| Stretch::By(2.0).place(10.0, k)).collect();
        assert_eq!(by, [0.0, 10.0, 22.0, 36.0, 52.0]);
        let times = [0.0, 10.0, 22.0, 36.4, 53.68];
        for (k, at) in times.into_iter().enumerate() {
            assert!((Stretch::Times(1.2).place(10.0, k as u32) - at).abs() < 1e-9);
        }
        assert_eq!(Stretch::Times(1.0).place(10.0, 3), 30.0);
    }

    #[test]
    fn a_spacing_that_shrinks_to_nothing_is_none() {
        assert!(Stretch::By(-3.0).positive(10.0, 5));
        assert!(!Stretch::By(-3.0).positive(10.0, 6));
        assert!(!Stretch::Times(-1.0).positive(10.0, 3));
    }
}
