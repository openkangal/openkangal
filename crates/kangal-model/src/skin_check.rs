// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the kept checks of finished skins look at (docs/design/judge-skins.md):
//! the distance to another skin, lines of light, cuts with their bend, and a
//! list of rules.

use crate::doc::{FeatureId, Reference};
use kangal_kernel::judge::rules::Rule;
use serde::{Deserialize, Serialize};

/// Which lines of light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightKind {
    /// Where the skin has the same angle to the light.
    #[default]
    Isophotes,
    /// Where the normal meets a straight lamp.
    Highlight,
    /// Where an eye sees a straight lamp mirrored.
    Reflection,
}

impl LightKind {
    pub const ALL: [LightKind; 3] = [
        LightKind::Isophotes,
        LightKind::Highlight,
        LightKind::Reflection,
    ];
    /// The dialog's list.
    pub const LABELS: &'static [&'static str] = &[
        "opt_judge_isophotes",
        "opt_judge_highlight",
        "opt_judge_reflection",
    ];
}

/// The rules of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkinRule {
    Gap,
    Angle,
    Jump,
    OpenEdges,
    ShortEdge,
    NarrowFace,
    LeastRadius,
    InnerLines,
    Degree,
}

impl SkinRule {
    pub const ALL: [SkinRule; 9] = [
        SkinRule::Gap,
        SkinRule::Angle,
        SkinRule::Jump,
        SkinRule::OpenEdges,
        SkinRule::ShortEdge,
        SkinRule::NarrowFace,
        SkinRule::LeastRadius,
        SkinRule::InnerLines,
        SkinRule::Degree,
    ];

    pub fn kernel(self) -> Rule {
        Rule::ALL[self as usize]
    }

    /// The limit of a new list, and whether the rule is on in it. The values
    /// are ours: no norm gives them.
    pub fn preset(self) -> (f64, bool) {
        match self {
            SkinRule::Gap => (0.01, true),
            SkinRule::Angle => (0.5_f64.to_radians(), true),
            SkinRule::Jump => (0.1, false),
            SkinRule::OpenEdges => (0.0, false),
            SkinRule::ShortEdge => (0.1, true),
            SkinRule::NarrowFace => (0.1, true),
            SkinRule::LeastRadius => (1.0, true),
            SkinRule::InnerLines => (20.0, false),
            SkinRule::Degree => (6.0, false),
        }
    }
}

/// A rule that is on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkinLimit {
    pub rule: SkinRule,
    /// mm, radians, a part of 1 or a number, as the rule is.
    pub limit: f64,
}

/// The settings of those checks. Values of the others stay as they are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkinCheck {
    /// Distance: the results compared with.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub against: Vec<FeatureId>,
    /// Distance: looked at from the other side too, the larger one told.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub both_ways: bool,
    /// Distance: farther places do not count, mm (parameter `Reach`).
    pub reach: f64,
    /// Distance: the largest one allowed, mm (parameter `Allowed`).
    pub allowed: f64,
    /// Distance: spikes so many times as long as the distance; 0: none
    /// (parameter `SpikeScale`).
    pub spike_scale: f64,
    #[serde(skip_serializing_if = "crate::doc::is_default")]
    pub light: LightKind,
    /// Isophotes: from one angle to the next, radians (parameter `StepAngle`).
    pub step_angle: f64,
    /// Lamps: a point the middle one goes through; absent: above the middle of
    /// the skins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lamp: Option<Reference>,
    /// Reflection: where the eye is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eye: Option<Reference>,
    /// Lamps, cuts and heights: from one to the next, mm (parameter `Spacing`).
    pub spacing: f64,
    /// How many of them (parameter `Count`).
    pub count: u32,
    /// Cuts: how far all are moved, mm (parameter `Offset`).
    pub offset: f64,
    /// Cuts: the length of a tooth for a bend of 1/mm, mm² (parameter
    /// `BendScale`).
    pub bend_scale: f64,
    /// List: the rules that are on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<SkinLimit>,
}

impl Default for SkinCheck {
    fn default() -> SkinCheck {
        SkinCheck {
            against: Vec::new(),
            both_ways: false,
            reach: 10.0,
            allowed: 0.1,
            spike_scale: 0.0,
            light: LightKind::Isophotes,
            step_angle: 15f64.to_radians(),
            lamp: None,
            eye: None,
            spacing: 10.0,
            count: 9,
            offset: 0.0,
            bend_scale: 100.0,
            rules: Vec::new(),
        }
    }
}

impl SkinCheck {
    /// The rules a new list has on.
    pub fn preset_rules() -> Vec<SkinLimit> {
        SkinRule::ALL
            .into_iter()
            .filter(|r| r.preset().1)
            .map(|rule| SkinLimit {
                rule,
                limit: rule.preset().0,
            })
            .collect()
    }

    pub fn limit_of(&self, rule: SkinRule) -> Option<f64> {
        self.rules.iter().find(|r| r.rule == rule).map(|r| r.limit)
    }

    /// The rule on with `limit`, or off.
    pub fn set_limit(&mut self, rule: SkinRule, limit: Option<f64>) {
        self.rules.retain(|r| r.rule != rule);
        if let Some(limit) = limit {
            self.rules.push(SkinLimit { rule, limit });
            self.rules.sort_by_key(|r| r.rule as usize);
        }
    }

    pub fn references(&self) -> impl Iterator<Item = &Reference> {
        self.lamp.iter().chain(&self.eye)
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.lamp.iter_mut().chain(&mut self.eye)
    }
}
