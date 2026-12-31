// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a drop or an impact as the document keeps them
//! (docs/design/impact-cases.md).

use super::{LeftUnbalance, Peak, RoomCourse, Shielding};
use serde::{Deserialize, Serialize};

/// A moment that is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BlowMoment {
    /// ms.
    pub time: f64,
    /// mm.
    pub displacement: Peak,
    /// MPa, true stress.
    pub von_mises: Peak,
    pub plastic_strain: Peak,
}

/// Where the energy is at one time, J, and how hard the blow is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BlowPoint {
    /// ms.
    pub time: f64,
    /// Of the motion.
    pub motion: f64,
    /// Kept by elastic strain.
    pub elastic: f64,
    /// Taken for good: by plastic strain, friction and breaking.
    pub taken: f64,
    /// Of the floor or wall, or of what holds the body that is hit, N; the
    /// mean since the point before.
    pub force: f64,
    /// The largest since the point before of the force through the filter asked
    /// for, N.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filtered: Option<f64>,
}

/// How far a computation of a blow can be trusted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlowTrust {
    #[default]
    Good,
    /// Usable with care.
    Fair,
    Poor,
}

impl BlowTrust {
    /// The text key of what it says.
    pub fn key(self) -> &'static str {
        match self {
            BlowTrust::Good => "ana_blow_good",
            BlowTrust::Fair => "ana_blow_fair",
            BlowTrust::Poor => "ana_blow_poor",
        }
    }
}

/// The verdict of the engine: nothing in the method makes the energy balance,
/// so what is missing says how good it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BlowQuality {
    pub trust: BlowTrust,
    /// The energy too much (above zero) or missing where it is furthest off,
    /// J; absent when it grew without bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off: Option<f64>,
    /// The size of it as a part of all that was given; absent when it grew
    /// without bound, or nothing was given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<f64>,
    /// When it was that far off, ms.
    pub at: f64,
    /// What speaks against the result, in words.
    pub doubts: Vec<String>,
}

/// The hardest a shaft bearing was pushed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BearingPush {
    /// Of the bearing.
    pub name: String,
    /// Square to the shaft, N.
    pub force: f64,
    /// When, ms.
    pub time: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ImpactValues {
    /// m/s, at the start.
    pub speed: f64,
    /// The largest von Mises stress over all steps in time, MPa, and when, ms.
    pub von_mises: Peak,
    pub stressed_at: f64,
    /// The first and the last time the floor or wall pushed, ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<[f64; 2]>,
    /// The speed afterwards over that before; 0 when it stays.
    pub rebound: f64,
    /// The part of the elements that broke.
    pub broken: f64,
    /// Absent: not judged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<BlowQuality>,
    /// Of the bodies that should hold what flies, when any was reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shield: Option<Shielding>,
    /// Of the body that let go what flies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<LeftUnbalance>,
    /// Of every shaft bearing in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bearings: Vec<BearingPush>,
    /// The pressure in the closed rooms over the time, ms.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rooms: Vec<RoomCourse>,
    /// Why it was not followed to its end, in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<String>,
    /// Those kept, by rising time.
    pub moments: Vec<BlowMoment>,
    /// The history, by rising time.
    pub history: Vec<BlowPoint>,
}

/// What the engine says among [`BlowQuality::doubts`] of a run in which an element
/// was pressed to nothing or the motion grew without bound.
pub const BROKE_DOWN: &str = "the numbers broke down before the end";

impl ImpactValues {
    /// Did the numbers break down? Then nothing is judged by them: no shield, no
    /// speed or unbalance that is left.
    pub fn broke_down(&self) -> bool {
        let quality = self.quality.as_ref();
        quality.is_some_and(|q| q.doubts.iter().any(|d| d == BROKE_DOWN))
    }

    /// The point with the largest force.
    pub fn hardest(&self) -> BlowPoint {
        let all = self.history.iter().copied();
        all.max_by(|a, b| a.force.total_cmp(&b.force))
            .unwrap_or_default()
    }

    /// The largest force through the filter and when, ms.
    pub fn hardest_filtered(&self) -> Option<[f64; 2]> {
        let all = self
            .history
            .iter()
            .filter_map(|p| Some([p.filtered?, p.time]));
        all.max_by(|a, b| a[0].total_cmp(&b[0]))
    }

    /// The largest plastic strain of the kept moments.
    pub fn plastic_strain(&self) -> Peak {
        let all = self.moments.iter().map(|m| m.plastic_strain);
        all.max_by(|a, b| a.value.total_cmp(&b.value))
            .unwrap_or_default()
    }

    /// The energy at the start, J.
    pub fn energy(&self) -> f64 {
        self.history.first().map_or(0.0, |p| p.motion + p.elastic)
    }

    /// The part of it that was taken for good.
    pub fn taken(&self) -> f64 {
        let last = self.history.last().map_or(0.0, |p| p.taken);
        if self.energy() > 0.0 {
            last / self.energy()
        } else {
            0.0
        }
    }

    /// The number of the kept moment with the largest stress.
    pub fn worst_moment(&self) -> usize {
        let all = self.moments.iter().enumerate();
        let worst = all.max_by(|a, b| a.1.von_mises.value.total_cmp(&b.1.von_mises.value));
        worst.map_or(0, |(i, _)| i)
    }
}

#[cfg(test)]
mod tests {
    use super::super::gives_impact::OF_IMPACT;
    use super::super::Values;
    use super::*;

    /// Nor is a verdict that stands beside the doubt.
    #[test]
    fn a_run_that_broke_down_gives_no_numbers() {
        let of = |doubt: &str| ImpactValues {
            speed: 1.0,
            rebound: 0.5,
            shield: Some(Shielding::default()),
            quality: Some(BlowQuality {
                doubts: vec![doubt.to_owned()],
                ..BlowQuality::default()
            }),
            ..ImpactValues::default()
        };
        let given = |v: ImpactValues| {
            let v = Values::Impact(v);
            let all = OF_IMPACT.numbers.iter();
            all.map(|n| (n.of)(&v).len()).sum::<usize>()
        };
        assert!(given(of("take smaller elements")) > 0);
        assert_eq!(given(of(BROKE_DOWN)), 0);
    }
}
