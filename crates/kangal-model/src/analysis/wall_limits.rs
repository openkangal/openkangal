// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines through walls whose stresses are held against the limits of a file
//! (docs/design/wall-limits.md). The file goes along as it was read, so the
//! analysis says the same without it.

use super::kept::is_usual;
use super::{Analysis, ItemId, StudyKind, SystemAxes};
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// A straight line from one side of a wall to the other.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WallLine {
    /// On the part as designed, mm.
    pub ends: [[f64; 3]; 2],
    /// It stands at a change of shape: the bending there goes away by
    /// yielding and counts with the warmth.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub at_change: bool,
}

/// A study that goes into the sums.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WallLoad {
    pub study: ItemId,
    /// The name the sums of the file have for it; empty: that of the study.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// Its loads are warmth or ways that are forced, which yielding relieves.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub secondary: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WallLimits {
    /// The text of the file with the limits.
    pub rules: String,
    /// The kind of case, one of those of the file; empty when it has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub case: String,
    pub lines: Vec<WallLine>,
    pub loads: Vec<WallLoad>,
    /// Round about an axis of these: the wall is one of a body of revolution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemAxes>,
    /// The empty state is not among those a range is taken over.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub never_empty: bool,
}

impl WallLimits {
    /// The most lines, and the longest file.
    pub const LINES: usize = 200;
    pub const LONGEST: usize = 200_000;

    pub(super) fn is_usable(&self) -> bool {
        let real = |l: &WallLine| {
            let [a, b] = l.ends.map(DVec3::from);
            a.is_finite() && b.is_finite() && a != b
        };
        self.lines.len() <= WallLimits::LINES
            && self.rules.len() <= WallLimits::LONGEST
            && self.lines.iter().all(real)
            && self.system.is_none_or(|s| s.is_usable())
    }
}

impl StudyKind {
    /// Do its stresses grow with its loads, so that they can be added up?
    pub fn adds_up(self) -> bool {
        matches!(self, StudyKind::Static | StudyKind::Combined)
    }
}

impl Analysis {
    /// Is `load` of a study there is?
    pub(super) fn has_load(&self, load: &WallLoad) -> bool {
        self.study(load.study).is_some()
    }
}
