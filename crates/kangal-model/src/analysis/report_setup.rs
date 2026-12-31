// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the report of an analysis holds and in which order
//! (docs/design/analysis-results-kept.md, "Report"), as the user set it.

use super::kept::is_usual;
use serde::{Deserialize, Serialize};

/// A section of the report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReportSection {
    /// The conclusion against the target, and what is doubtful.
    Summary,
    Materials,
    Mesh,
    Connections,
    Restraints,
    Loads,
    Results,
    Forces,
    Pictures,
    Values,
    /// How far the results can be trusted, by the checks that ran.
    Trust,
}

impl ReportSection {
    /// All of them in their usual order.
    pub const ALL: [ReportSection; 11] = [
        ReportSection::Summary,
        ReportSection::Materials,
        ReportSection::Mesh,
        ReportSection::Connections,
        ReportSection::Restraints,
        ReportSection::Loads,
        ReportSection::Results,
        ReportSection::Forces,
        ReportSection::Pictures,
        ReportSection::Values,
        ReportSection::Trust,
    ];

    /// The text key of its heading.
    #[doc(hidden)]
    pub fn key(self) -> &'static str {
        match self {
            ReportSection::Summary => "ana_sec_summary",
            ReportSection::Materials => "ana_sec_materials",
            ReportSection::Mesh => "ana_sec_mesh",
            ReportSection::Connections => "ana_sec_connections",
            ReportSection::Restraints => "ana_sec_restraints",
            ReportSection::Loads => "ana_sec_loads",
            ReportSection::Results => "ana_sec_results",
            ReportSection::Forces => "ana_sec_forces",
            ReportSection::Pictures => "ana_sec_pictures",
            ReportSection::Values => "ana_sec_values",
            ReportSection::Trust => "ana_sec_trust",
        }
    }
}

/// The report as the user wants it. Everything typed is the user's; an
/// empty text is not written.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportSetup {
    /// Absent: the name of the analysis.
    #[serde(skip_serializing_if = "is_usual")]
    pub title: String,
    #[serde(skip_serializing_if = "is_usual")]
    pub author: String,
    #[serde(skip_serializing_if = "is_usual")]
    pub notes: String,
    /// The safety factor the conclusion is drawn against.
    pub target: f64,
    /// The sections in their order, and whether each goes in. A section that
    /// is not named goes in at its usual place.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<(ReportSection, bool)>,
    /// It is written beside the analysis after each run.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_itself: bool,
}

impl Default for ReportSetup {
    fn default() -> Self {
        ReportSetup {
            title: String::new(),
            author: String::new(),
            notes: String::new(),
            target: ReportSetup::TARGET,
            sections: Vec::new(),
            by_itself: false,
        }
    }
}

impl ReportSetup {
    /// The usual target.
    pub const TARGET: f64 = 1.5;

    /// Every section once: those named in their order, each of the others
    /// after the one it usually follows.
    pub fn all_sections(&self) -> Vec<(ReportSection, bool)> {
        let mut out: Vec<(ReportSection, bool)> = Vec::new();
        for s in &self.sections {
            if !out.iter().any(|o| o.0 == s.0) {
                out.push(*s);
            }
        }
        for (i, own) in ReportSection::ALL.into_iter().enumerate() {
            if out.iter().any(|o| o.0 == own) {
                continue;
            }
            let before = i.checked_sub(1).map(|i| ReportSection::ALL[i]);
            let after = out.iter().position(|o| Some(o.0) == before);
            out.insert(after.map_or(0, |at| at + 1), (own, true));
        }
        out
    }

    pub(super) fn is_usable(&self) -> bool {
        self.target.is_finite() && self.target > 0.0
    }
}
