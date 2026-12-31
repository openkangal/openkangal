// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a material does with a partner or in a process: friction pairs and
//! manufacturing processes (docs/design/material-data.md, "Lists").

use crate::error::DataError;
use crate::unit::Dimension;
use crate::value::{Quality, Value};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Friction against one partner in one state of the surfaces.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrictionPair {
    /// The name of the other material.
    pub partner: String,
    /// `dry`, `oiled`, a coating; empty: not said.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub state: String,
    /// At rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sticking: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sliding: Option<Value>,
}

impl FrictionPair {
    pub(crate) fn check(&self) -> Result<(), DataError> {
        if self.partner.trim().is_empty() {
            return Err(DataError::PartMissing("the partner"));
        }
        let given: Vec<&Value> = self.sticking.iter().chain(&self.sliding).collect();
        if given.is_empty() {
            return Err(DataError::PartMissing("a coefficient"));
        }
        given.into_iter().try_for_each(|v| {
            v.non_negative_at(crate::ROOM_TEMPERATURE, Dimension::Ratio)
                .map(drop)
        })
    }
}

/// The ways of making a part a material can be suited to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Process {
    #[default]
    Milling,
    Turning,
    Grinding,
    SheetForming,
    Forging,
    Extrusion,
    SandCasting,
    InvestmentCasting,
    DieCasting,
    InjectionMoulding,
    LaserPowderBed,
    FilamentPrinting,
    ResinPrinting,
    PowderSintering,
    Welding,
}

impl Process {
    pub const ALL: &'static [Process] = &[
        Process::Milling,
        Process::Turning,
        Process::Grinding,
        Process::SheetForming,
        Process::Forging,
        Process::Extrusion,
        Process::SandCasting,
        Process::InvestmentCasting,
        Process::DieCasting,
        Process::InjectionMoulding,
        Process::LaserPowderBed,
        Process::FilamentPrinting,
        Process::ResinPrinting,
        Process::PowderSintering,
        Process::Welding,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Process::Milling => "Milling",
            Process::Turning => "Turning",
            Process::Grinding => "Grinding",
            Process::SheetForming => "Sheet forming",
            Process::Forging => "Forging",
            Process::Extrusion => "Extrusion",
            Process::SandCasting => "Sand casting",
            Process::InvestmentCasting => "Investment casting",
            Process::DieCasting => "Die casting",
            Process::InjectionMoulding => "Injection moulding",
            Process::LaserPowderBed => "Laser powder bed",
            Process::FilamentPrinting => "Filament printing",
            Process::ResinPrinting => "Resin printing",
            Process::PowderSintering => "Powder sintering",
            Process::Welding => "Welding",
        }
    }
}

/// How well a material goes through a process.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fitness {
    #[default]
    Suited,
    /// With care: preheating, special tools, a treatment after it.
    WithCare,
    Unsuited,
}

impl Fitness {
    pub const ALL: [Fitness; 3] = [Fitness::Suited, Fitness::WithCare, Fitness::Unsuited];

    pub fn label(self) -> &'static str {
        match self {
            Fitness::Suited => "Suited",
            Fitness::WithCare => "With care",
            Fitness::Unsuited => "Not suited",
        }
    }
}

impl fmt::Display for Fitness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// One process of a material.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessFit {
    pub process: Process,
    pub fitness: Fitness,
    /// The thinnest wall the process makes of this material.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smallest_wall: Option<Value>,
    #[serde(default)]
    pub quality: Quality,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

impl ProcessFit {
    pub(crate) fn check(&self) -> Result<(), DataError> {
        let at = crate::ROOM_TEMPERATURE;
        match &self.smallest_wall {
            Some(v) => v.positive_at(at, Dimension::Length).map(drop),
            None => Ok(()),
        }
    }
}

/// Is one name there twice?
pub(crate) fn check_names(names: impl Iterator<Item = String>) -> Result<(), DataError> {
    let mut seen: Vec<String> = Vec::new();
    for name in names {
        if seen.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
            return Err(DataError::Twice(name));
        }
        seen.push(name);
    }
    Ok(())
}
