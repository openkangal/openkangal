// SPDX-License-Identifier: AGPL-3.0-or-later
//! The unit systems a document can keep (docs/design/document-units.md).
//! Only what is shown and typed follows them: stored values stay mm and SI.

use serde::{Deserialize, Serialize};

/// The units a document is shown and typed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitSystem {
    #[serde(rename = "mm")]
    Mm,
    #[serde(rename = "m")]
    M,
    #[serde(rename = "cm")]
    Cm,
    #[serde(rename = "in")]
    Inch,
    #[serde(rename = "ft-in")]
    FootInch,
}

impl UnitSystem {
    pub const ALL: [UnitSystem; 5] = [
        UnitSystem::Mm,
        UnitSystem::M,
        UnitSystem::Cm,
        UnitSystem::Inch,
        UnitSystem::FootInch,
    ];

    /// The names as files and settings keep them, by [`Self::ALL`].
    pub const NAMES: [&'static str; 5] = ["mm", "m", "cm", "in", "ft-in"];

    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    pub fn from_name(name: &str) -> Option<UnitSystem> {
        let at = Self::NAMES.iter().position(|n| *n == name.trim())?;
        Some(Self::ALL[at])
    }

    /// mm in its unit of length; feet with inches count in inches.
    pub fn length(self) -> f64 {
        match self {
            UnitSystem::Mm => 1.0,
            UnitSystem::M => 1000.0,
            UnitSystem::Cm => 10.0,
            UnitSystem::Inch | UnitSystem::FootInch => 25.4,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_and_the_settings_name_a_system_alike() {
        for u in UnitSystem::ALL {
            assert_eq!(UnitSystem::from_name(u.name()), Some(u));
            assert_eq!(serde_json::to_value(u).unwrap(), u.name());
        }
        assert_eq!(UnitSystem::from_name("parsec"), None);
    }
}
