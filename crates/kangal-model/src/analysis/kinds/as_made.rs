// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a part differs from the small polished bars the curves of its material
//! were measured with (docs/design/study-kinds.md, "Fatigue"). How much each
//! takes away stands in `kangal_fatigue::Factors`.

use serde::{Deserialize, Serialize};

/// The finish of the surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Finish {
    #[default]
    Polished,
    Ground,
    /// Machined or cold drawn.
    Machined,
    HotRolled,
    Forged,
    /// By the mean roughness depth Rz, µm.
    Rough(f64),
}

impl Finish {
    pub const KEYS: &'static [&'static str] = &[
        "ana_finish_polished",
        "ana_finish_ground",
        "ana_finish_machined",
        "ana_finish_rolled",
        "ana_finish_forged",
        "ana_finish_rough",
    ];

    pub fn index(self) -> usize {
        match self {
            Finish::Polished => 0,
            Finish::Ground => 1,
            Finish::Machined => 2,
            Finish::HotRolled => 3,
            Finish::Forged => 4,
            Finish::Rough(_) => 5,
        }
    }

    /// The one of row `index`, with its usual value.
    pub fn of_index(index: usize) -> Finish {
        match index {
            1 => Finish::Ground,
            2 => Finish::Machined,
            3 => Finish::HotRolled,
            4 => Finish::Forged,
            5 => Finish::Rough(6.3),
            _ => Finish::Polished,
        }
    }
}

/// The share of parts that reach the life.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reached {
    #[default]
    Half,
    Percent90,
    Percent95,
    Percent99,
    Percent999,
    Percent9999,
}

impl Reached {
    pub const ALL: [Reached; 6] = [
        Reached::Half,
        Reached::Percent90,
        Reached::Percent95,
        Reached::Percent99,
        Reached::Percent999,
        Reached::Percent9999,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "ana_reached_half",
        "ana_reached_90",
        "ana_reached_95",
        "ana_reached_99",
        "ana_reached_999",
        "ana_reached_9999",
    ];

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Surface, size and scatter of the parts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AsMade {
    #[serde(default)]
    pub finish: Finish,
    /// The diameter or thickness that is bent, mm; none: as small as a test
    /// bar, or pulled evenly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    #[serde(default)]
    pub reached: Reached,
    /// A factor of one's own on the endurance limit: a treatment of the
    /// surface, corrosion, a notch the model does not have; none: 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factor: Option<f64>,
}

impl AsMade {
    /// Like the bars of the curve.
    pub const USUAL: AsMade = AsMade {
        finish: Finish::Polished,
        size: None,
        reached: Reached::Half,
        factor: None,
    };
    /// mm: the rule for the size holds up to here.
    pub const LARGEST: f64 = 254.0;

    /// The largest factor of one's own; more than a treatment ever gives.
    pub const MOST: f64 = 3.0;

    /// As stamps write it: what they said before there was a factor stays.
    pub(super) fn stamp(&self) -> String {
        let mut text = format!(
            "AsMade {{ finish: {:?}, size: {:?}, reached: {:?} }}",
            self.finish, self.size, self.reached
        );
        if let Some(f) = self.factor {
            text += &format!("factor {f:?}");
        }
        text
    }

    pub fn is_usual(&self) -> bool {
        *self == AsMade::USUAL
    }

    pub(super) fn is_usable(&self) -> bool {
        let rough = match self.finish {
            Finish::Rough(rz) => rz.is_finite() && rz > 0.0,
            _ => true,
        };
        let factor = (self.factor).is_none_or(|f| f > 0.0 && f <= AsMade::MOST);
        rough && factor && (self.size).is_none_or(|d| d > 0.0 && d <= AsMade::LARGEST)
    }
}
