// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a fatigue case counts sharp notches and what its load events do to
//! each other (docs/design/study-kinds.md, "Fatigue"). What each rule does
//! stands in `kangal_fatigue`.

use serde::{Deserialize, Serialize};

/// The stress that counts at a notch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum NotchRule {
    /// The peak at the skin.
    #[default]
    Peak,
    /// The mean over twice this length below the skin, mm; 0: the length of
    /// the material.
    Line(f64),
    /// That at half of this length.
    Point(f64),
}

impl NotchRule {
    pub const KEYS: &'static [&'static str] =
        &["ana_notch_peak", "ana_notch_line", "ana_notch_point"];
    /// mm.
    pub const LONGEST: f64 = 100.0;

    pub fn index(self) -> usize {
        match self {
            NotchRule::Peak => 0,
            NotchRule::Line(_) => 1,
            NotchRule::Point(_) => 2,
        }
    }

    /// The one of row `index`, with the length `mm`.
    pub fn of_index(index: usize, mm: f64) -> NotchRule {
        match index {
            1 => NotchRule::Line(mm),
            2 => NotchRule::Point(mm),
            _ => NotchRule::Peak,
        }
    }

    pub fn length(self) -> Option<f64> {
        match self {
            NotchRule::Peak => None,
            NotchRule::Line(mm) | NotchRule::Point(mm) => Some(mm),
        }
    }

    pub(super) fn is_usual(&self) -> bool {
        *self == NotchRule::Peak
    }

    pub(super) fn is_usable(&self) -> bool {
        (self.length()).is_none_or(|mm| (0.0..=NotchRule::LONGEST).contains(&mm))
    }
}

/// What load events do to each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventsMeet {
    /// The top of one follows the bottom of another as often as it can.
    #[default]
    Worst,
    /// Each is counted by itself.
    Never,
    /// In the order they stand in the study.
    InOrder,
}

impl EventsMeet {
    pub const ALL: [EventsMeet; 3] = [EventsMeet::Worst, EventsMeet::Never, EventsMeet::InOrder];
    pub const KEYS: &'static [&'static str] =
        &["ana_meet_worst", "ana_meet_never", "ana_meet_order"];

    pub fn index(self) -> usize {
        self as usize
    }

    pub(super) fn is_usual(&self) -> bool {
        *self == EventsMeet::Worst
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_has_its_row() {
        for i in 0..NotchRule::KEYS.len() {
            assert_eq!(NotchRule::of_index(i, 0.2).index(), i);
        }
        for (i, meet) in EventsMeet::ALL.into_iter().enumerate() {
            assert_eq!(meet.index(), i);
        }
        assert_eq!(EventsMeet::ALL.len(), EventsMeet::KEYS.len());
        assert!(NotchRule::Line(0.0).is_usable() && !NotchRule::Point(-1.0).is_usable());
        assert!(!NotchRule::Line(f64::NAN).is_usable());
    }
}
