// SPDX-License-Identifier: AGPL-3.0-or-later
//! By which rules a fatigue case counts stresses and cycles
//! (docs/design/study-kinds.md, "Fatigue"). What each rule does stands in
//! `kangal_fatigue`; which one is proposed follows from the material.

use serde::{Deserialize, Serialize};

fn is_usual<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// The one number that is made of a state of stress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum CountedStress {
    /// By the material and the loads.
    #[default]
    Proposed,
    /// Von Mises with a sign: ductile metals, directions that stand still.
    VonMises,
    /// Along the largest principal stress: brittle materials, directions that
    /// stand still.
    LargestPull,
    /// Along this direction, in the axes of the part.
    Direction([f64; 3]),
    /// The plane on which the pull does the most.
    PlaneByPull,
    /// The plane on which shear and so many times the pull across it do the
    /// most.
    PlaneByShear(f64),
}

impl CountedStress {
    /// The last one cannot be used by local strains.
    pub const KEYS: &'static [&'static str] = &[
        "ana_counts_proposed",
        "ana_counts_von_mises",
        "ana_counts_pull",
        "ana_counts_direction",
        "ana_counts_plane_pull",
        "ana_counts_plane_shear",
    ];

    pub fn index(self) -> usize {
        match self {
            CountedStress::Proposed => 0,
            CountedStress::VonMises => 1,
            CountedStress::LargestPull => 2,
            CountedStress::Direction(_) => 3,
            CountedStress::PlaneByPull => 4,
            CountedStress::PlaneByShear(_) => 5,
        }
    }

    /// The one of row `index`, with its usual value.
    pub fn of_index(index: usize) -> CountedStress {
        match index {
            1 => CountedStress::VonMises,
            2 => CountedStress::LargestPull,
            3 => CountedStress::Direction([1.0, 0.0, 0.0]),
            4 => CountedStress::PlaneByPull,
            5 => CountedStress::PlaneByShear(0.3),
            _ => CountedStress::Proposed,
        }
    }

    fn is_usable(&self) -> bool {
        match self {
            CountedStress::Direction(d) => {
                d.iter().all(|v| v.is_finite()) && d.iter().any(|v| v.abs() > 1e-9)
            }
            CountedStress::PlaneByShear(k) => (0.0..=2.0).contains(k),
            _ => true,
        }
    }
}

/// How the mean stress of a cycle counts against an S-N curve.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum MeanRule {
    /// By the best data the material has for it.
    #[default]
    Proposed,
    /// Not at all.
    Ignored,
    Goodman,
    Soderberg,
    Gerber,
    /// Smith, Watson and Topper.
    LargestStress,
    /// Walker, with this exponent.
    Walker(f64),
    /// By this mean stress sensitivity.
    Sensitivity(f64),
}

impl MeanRule {
    pub const KEYS: &'static [&'static str] = &[
        "ana_mean_proposed",
        "ana_mean_ignored",
        "ana_mean_goodman",
        "ana_mean_soderberg",
        "ana_mean_gerber",
        "ana_mean_swt",
        "ana_mean_walker",
        "ana_mean_sensitivity",
    ];

    pub fn index(self) -> usize {
        match self {
            MeanRule::Proposed => 0,
            MeanRule::Ignored => 1,
            MeanRule::Goodman => 2,
            MeanRule::Soderberg => 3,
            MeanRule::Gerber => 4,
            MeanRule::LargestStress => 5,
            MeanRule::Walker(_) => 6,
            MeanRule::Sensitivity(_) => 7,
        }
    }

    /// The one of row `index`, with a value to start from.
    pub fn of_index(index: usize) -> MeanRule {
        match index {
            1 => MeanRule::Ignored,
            2 => MeanRule::Goodman,
            3 => MeanRule::Soderberg,
            4 => MeanRule::Gerber,
            5 => MeanRule::LargestStress,
            // The same as Smith, Watson and Topper until another is typed.
            6 => MeanRule::Walker(0.5),
            7 => MeanRule::Sensitivity(0.3),
            _ => MeanRule::Proposed,
        }
    }

    /// The number of the rules that have one.
    pub fn number(self) -> Option<f64> {
        match self {
            MeanRule::Walker(v) | MeanRule::Sensitivity(v) => Some(v),
            _ => None,
        }
    }

    /// The same rule with `v`; `None` when `v` is outside what it can be.
    pub fn with_number(self, v: f64) -> Option<MeanRule> {
        let next = match self {
            MeanRule::Walker(_) => MeanRule::Walker(v),
            MeanRule::Sensitivity(_) => MeanRule::Sensitivity(v),
            _ => return None,
        };
        next.is_usable().then_some(next)
    }

    fn is_usable(&self) -> bool {
        match self {
            MeanRule::Walker(g) => *g > 0.0 && *g <= 1.0,
            MeanRule::Sensitivity(m) => (0.0..1.0).contains(m),
            _ => true,
        }
    }
}

/// How the mean stress of a cycle counts by local strains.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StrainMeanRule {
    /// Smith, Watson and Topper.
    #[default]
    LargestStress,
    Morrow,
    Ignored,
}

impl StrainMeanRule {
    pub const ALL: [StrainMeanRule; 3] = [
        StrainMeanRule::LargestStress,
        StrainMeanRule::Morrow,
        StrainMeanRule::Ignored,
    ];
    pub const KEYS: &'static [&'static str] =
        &["ana_mean_swt", "ana_mean_morrow", "ana_mean_ignored"];

    pub fn index(self) -> usize {
        self as usize
    }
}

/// What cycles below the last point of an S-N curve do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BelowCurve {
    /// What the curve says: nothing below an endurance limit, else its last
    /// slope goes on.
    #[default]
    AsCurve,
    NoDamage,
    /// The last slope goes on.
    SameSlope,
    /// A flatter one goes on (Haibach).
    Flatter,
}

impl BelowCurve {
    pub const ALL: [BelowCurve; 4] = [
        BelowCurve::AsCurve,
        BelowCurve::NoDamage,
        BelowCurve::SameSlope,
        BelowCurve::Flatter,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "ana_below_curve",
        "ana_below_none",
        "ana_below_same",
        "ana_below_flatter",
    ];

    pub fn index(self) -> usize {
        self as usize
    }
}

/// What grows until the wanted life is just reached.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reserve {
    /// The loads as a whole.
    #[default]
    Loads,
    /// The swing alone; the mean of every cycle stays.
    Amplitude,
}

impl Reserve {
    pub const ALL: [Reserve; 2] = [Reserve::Loads, Reserve::Amplitude];
    pub const KEYS: &'static [&'static str] = &["ana_reserve_loads", "ana_reserve_amplitude"];

    pub fn index(self) -> usize {
        self as usize
    }
}

/// The rules of a fatigue case. The usual ones are proposed by the material.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Judging {
    #[serde(skip_serializing_if = "is_usual")]
    pub stress: CountedStress,
    #[serde(skip_serializing_if = "is_usual")]
    pub mean: MeanRule,
    #[serde(skip_serializing_if = "is_usual")]
    pub strain_mean: StrainMeanRule,
    #[serde(skip_serializing_if = "is_usual")]
    pub below: BelowCurve,
    #[serde(skip_serializing_if = "is_usual")]
    pub reserve: Reserve,
}

impl Judging {
    pub fn is_usual(&self) -> bool {
        *self == Judging::default()
    }

    /// Without the rules that say nothing `by_strain`, or for an S-N curve,
    /// or beside each other: those back at their usual value.
    pub fn fitting(self, by_strain: bool) -> Judging {
        let mut out = self;
        if by_strain {
            out.mean = MeanRule::default();
            out.below = BelowCurve::default();
            out.reserve = Reserve::default();
            if matches!(out.stress, CountedStress::PlaneByShear(_)) {
                out.stress = CountedStress::default();
            }
        } else {
            out.strain_mean = StrainMeanRule::default();
        }
        // The pull across the plane is the mean stress there, and grows with
        // the loads.
        if matches!(out.stress, CountedStress::PlaneByShear(_)) {
            out.mean = MeanRule::default();
            out.reserve = Reserve::default();
        }
        out
    }

    /// Is every value within its limits, and does every rule count?
    pub(super) fn is_usable(&self, by_strain: bool) -> bool {
        self.stress.is_usable() && self.mean.is_usable() && self.fitting(by_strain) == *self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_has_its_row_and_comes_back() {
        for i in 0..CountedStress::KEYS.len() {
            assert_eq!(CountedStress::of_index(i).index(), i);
            assert!(CountedStress::of_index(i).is_usable());
        }
        for i in 0..MeanRule::KEYS.len() {
            assert_eq!(MeanRule::of_index(i).index(), i);
            assert!(MeanRule::of_index(i).is_usable());
        }
        let in_order = |all: &[usize], keys: &[&str]| {
            assert_eq!(all, (0..keys.len()).collect::<Vec<_>>());
        };
        in_order(
            &StrainMeanRule::ALL.map(|r| r.index()),
            StrainMeanRule::KEYS,
        );
        in_order(&BelowCurve::ALL.map(|r| r.index()), BelowCurve::KEYS);
        in_order(&Reserve::ALL.map(|r| r.index()), Reserve::KEYS);
    }

    #[test]
    fn rules_without_an_effect_fall_back_and_are_no_setting() {
        let by_curve = Judging {
            stress: CountedStress::PlaneByShear(0.3),
            below: BelowCurve::Flatter,
            ..Judging::default()
        };
        assert!(by_curve.is_usable(false) && !by_curve.is_usable(true));
        assert!(by_curve.fitting(true).is_usual());
        let both = Judging {
            mean: MeanRule::Gerber,
            ..by_curve
        };
        assert!(!both.is_usable(false));
        assert_eq!(both.fitting(false), by_curve);
        let bad = MeanRule::Sensitivity(0.3).with_number(1.0);
        assert_eq!(bad, None);
    }
}
