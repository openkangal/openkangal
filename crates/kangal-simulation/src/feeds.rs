// SPDX-License-Identifier: AGPL-3.0-or-later
//! Feeds: a solution as an input of another study, and the table of which
//! kinds feed which (docs/design/study-frame.md, "Feeds"). The table holds
//! every pair planned; a pair works once both kinds are registered.

use crate::items::ItemId;
use serde::{Deserialize, Serialize};

/// What travels along a feed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quantity {
    /// The stress in the elements, as geometric stiffness.
    StressState,
    /// The stress tensor at the nodes, to judge its cycles.
    StressTensor,
    /// Shapes and frequencies.
    Modes,
    /// Temperature at the nodes, as thermal strain.
    Temperature,
    /// The temperature a transient study starts from.
    StartTemperature,
}

/// In words, for a refusal.
impl std::fmt::Display for Quantity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Quantity::StressState => "the stress state",
            Quantity::StressTensor => "the stress at the nodes",
            Quantity::Modes => "the modes",
            Quantity::Temperature => "the temperature",
            Quantity::StartTemperature => "the start temperature",
        })
    }
}

/// Which result of the source travels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepChoice {
    /// The one there is.
    #[default]
    Only,
    /// Modes `first` to `last`, counted from 1.
    Modes { first: usize, last: usize },
    /// The result at this time, s.
    Time(f64),
    /// The worst one over the time.
    Worst,
}

/// The choices a feed offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steps {
    Only,
    Modes,
    Time,
}

impl Steps {
    /// Is `choice` one of them, with usable numbers?
    pub fn allow(self, choice: StepChoice) -> bool {
        match (self, choice) {
            (Steps::Only, StepChoice::Only) => true,
            (Steps::Modes, StepChoice::Modes { first, last }) => first >= 1 && last >= first,
            (Steps::Time, StepChoice::Time(t)) => t.is_finite() && t >= 0.0,
            (Steps::Time, StepChoice::Worst) => true,
            _ => false,
        }
    }
}

fn one() -> f64 {
    1.0
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

fn is_only(v: &StepChoice) -> bool {
    *v == StepChoice::Only
}

/// A solution as an input of the study that holds the feed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feed {
    /// The study whose solution travels. Absent when it was deleted: the
    /// receiver is then incomplete, and not silently computed without.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<ItemId>,
    pub what: Quantity,
    #[serde(default, skip_serializing_if = "is_only")]
    pub step: StepChoice,
    /// The factor on what travels.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f64,
}

impl Feed {
    /// All of `what`, of the one result, as it is.
    pub fn new(from: ItemId, what: Quantity) -> Feed {
        Feed {
            from: Some(from),
            what,
            step: StepChoice::Only,
            scale: 1.0,
        }
    }

    pub fn at(self, step: StepChoice) -> Feed {
        Feed { step, ..self }
    }

    pub fn scaled(self, scale: f64) -> Feed {
        Feed { scale, ..self }
    }
}

/// One line of the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeedRule {
    /// Keys of kinds of study.
    pub from: &'static str,
    pub to: &'static str,
    pub what: Quantity,
    /// The field of the source that travels.
    pub field: &'static str,
    pub steps: Steps,
    /// A factor makes sense: the quantity is proportional to its loads. A
    /// temperature or a mode has none.
    pub scales: bool,
    /// Several sources add up.
    pub adds: bool,
}

const fn stress(to: &'static str, what: Quantity) -> FeedRule {
    FeedRule {
        from: "static",
        to,
        what,
        field: "stress",
        steps: Steps::Only,
        scales: true,
        adds: true,
    }
}

const fn modes(to: &'static str) -> FeedRule {
    FeedRule {
        from: "frequency",
        to,
        what: Quantity::Modes,
        field: "mode_shape",
        steps: Steps::Modes,
        scales: false,
        adds: false,
    }
}

const fn heat(from: &'static str, to: &'static str, what: Quantity, steps: Steps) -> FeedRule {
    FeedRule {
        from,
        to,
        what,
        field: "temperature",
        steps,
        scales: false,
        adds: false,
    }
}

/// Which kinds feed which.
pub const RULES: &[FeedRule] = &[
    stress("frequency", Quantity::StressState),
    stress("buckling", Quantity::StressState),
    stress("fatigue", Quantity::StressTensor),
    modes("harmonic"),
    modes("transient"),
    modes("random"),
    heat(
        "thermal_steady",
        "static",
        Quantity::Temperature,
        Steps::Only,
    ),
    heat(
        "thermal_transient",
        "static",
        Quantity::Temperature,
        Steps::Time,
    ),
    heat(
        "thermal_steady",
        "thermal_transient",
        Quantity::StartTemperature,
        Steps::Only,
    ),
];

/// What the kind `to` can be fed with.
pub fn into_kind(to: &str) -> Vec<&'static FeedRule> {
    RULES.iter().filter(|r| r.to == to).collect()
}
