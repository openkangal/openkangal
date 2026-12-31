// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hand calculations kept beside a study (docs/design/hand-calculation.md):
//! which formula, what the user typed and where the study is read. The
//! numbers of both are worked out when they are shown, so they follow the
//! study and the part.

use super::{Analysis, ItemId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HandCheck {
    pub id: ItemId,
    /// `Hand Calculation.1`.
    pub name: String,
    pub study: ItemId,
    /// The id of the formula; one this program does not know is kept.
    pub formula: String,
    /// The inputs the user typed, by their ids; the others are proposed from
    /// the part and the study.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub typed: BTreeMap<String, f64>,
    /// Where the study is read, mm; absent: its largest value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[f64; 3]>,
}

impl HandCheck {
    /// The base of its name.
    pub const BASE: &'static str = "Hand Calculation";

    fn is_usable(&self) -> bool {
        let typed = self.typed.values().all(|v| v.is_finite());
        typed && self.at.iter().flatten().all(|v| v.is_finite())
    }
}

impl Analysis {
    pub fn hand_check(&self, id: ItemId) -> Option<&HandCheck> {
        self.hand_checks.iter().find(|h| h.id == id)
    }

    /// Those of studies that are gone go too.
    pub(super) fn drop_lost_checks(&mut self) {
        let studies = &self.studies;
        let known = |h: &HandCheck| studies.iter().any(|s| s.id == h.study);
        self.hand_checks.retain(known);
    }

    /// The name of a hand calculation that cannot be used, if there is one.
    pub(super) fn bad_hand_check(&self) -> Option<&str> {
        let bad = |h: &&HandCheck| !h.is_usable() || self.study(h.study).is_none();
        self.hand_checks.iter().find(bad).map(|h| h.name.as_str())
    }
}
