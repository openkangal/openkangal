// SPDX-License-Identifier: AGPL-3.0-or-later
//! The highest stresses of a solution with what is known of them, and the
//! largest one away from false peaks (docs/design/solution-quality.md, "False
//! peaks"). Both are kept with the numbers of the study, so that sensors,
//! reports and graphs give the same ones without the mesh.

use super::kinds::Basis;
use super::{ItemId, Shown, Study, StudyKind};
use serde::{Deserialize, Serialize};

/// The number of a study that [`StressPeaks::away`] is.
pub const VON_MISES_AWAY: &str = "max_von_mises_away";

/// Why the stress at a place may be the model's and not the part's.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FalseBy {
    /// A sharp inner corner, by the angle of its material in degrees.
    InnerCorner(f64),
    /// The border of what holds the part.
    SupportBorder,
}

/// What finer meshes at a place alone made of its stress.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Tried {
    /// It is real: MPa, give or take `band`.
    Settled {
        value: f64,
        band: f64,
    },
    /// It changes with the mesh and nothing says it is endless.
    Changing,
    /// It grows with every finer mesh.
    Endless,
    Unknown,
}

/// A place tried on finer meshes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PeakTrial {
    /// The size of the elements there, mm, and the stress, MPa: coarse to
    /// fine.
    pub meshes: Vec<[f64; 2]>,
    pub found: Tried,
}

/// One of the highest places.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HighPlace {
    /// MPa, the largest of all steps.
    pub von_mises: f64,
    pub at: [f64; 3],
    /// The step it is of.
    pub step: usize,
    /// The analysed body; absent: the only solid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<ItemId>,
    /// Absent: nothing says that it is false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub false_by: Option<FalseBy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trial: Option<PeakTrial>,
}

/// The largest stress of a body away from false peaks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AwayValue {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<ItemId>,
    /// MPa, the largest of all steps.
    pub von_mises: f64,
    pub at: [f64; 3],
    /// So far around the false peaks nothing was looked at, mm; 0: there is
    /// none.
    pub left_out: f64,
    /// False: the value still falls when more is left out.
    pub settled: bool,
}

/// What is known of the highest stresses of a solution.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StressPeaks {
    /// The highest first, over all bodies.
    pub highest: Vec<HighPlace>,
    /// Of each body that has a place away from false peaks.
    pub away: Vec<AwayValue>,
}

impl HighPlace {
    /// Is it taken for the model's? What finer meshes said counts for more
    /// than what lies there.
    pub fn is_false(&self) -> bool {
        match self.trial.as_ref().map(|t| t.found) {
            Some(Tried::Settled { .. }) => false,
            Some(Tried::Endless) => true,
            Some(Tried::Changing | Tried::Unknown) | None => self.false_by.is_some(),
        }
    }
}

impl StressPeaks {
    /// The largest one away from false peaks over all bodies.
    pub fn away(&self) -> Option<&AwayValue> {
        let all = self.away.iter();
        all.max_by(|a, b| a.von_mises.total_cmp(&b.von_mises))
    }

    /// Is the highest stress of all false?
    pub fn is_highest_false(&self) -> bool {
        self.highest.first().is_some_and(HighPlace::is_false)
    }
}

impl StudyKind {
    /// Do its stresses stand on solid elements under loads, so that they can
    /// be looked through for false peaks?
    pub fn has_peaks(self) -> bool {
        let about = self.about();
        let on_mesh = about.basis == Basis::Mesh || matches!(self, StudyKind::Combined);
        let stress = about.gives.numbers.iter().any(|g| g.id == "max_von_mises");
        // The stresses of a buckling case are not among its fields.
        on_mesh && stress && about.gives.fields.contains(&Shown::VonMises)
    }
}

impl Study {
    /// What is known of the highest stresses of its last solution.
    pub fn peaks(&self) -> Option<&StressPeaks> {
        self.solution.as_ref()?.peaks.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Analysis, Solution, StaticValues, Values};

    fn place(von_mises: f64, false_by: Option<FalseBy>, found: Option<Tried>) -> HighPlace {
        HighPlace {
            von_mises,
            at: [von_mises, 0.0, 0.0],
            step: 0,
            body: None,
            false_by,
            trial: found.map(|found| PeakTrial {
                meshes: vec![[1.0, 5.0], [0.5, 6.0], [0.25, 7.0]],
                found,
            }),
        }
    }

    #[test]
    fn what_was_tried_counts_for_more_than_what_lies_there() {
        let border = Some(FalseBy::SupportBorder);
        let settled = Tried::Settled {
            value: 7.0,
            band: 0.2,
        };
        assert!(place(9.0, border, None).is_false());
        assert!(!place(9.0, border, Some(settled)).is_false());
        assert!(place(9.0, None, Some(Tried::Endless)).is_false());
        assert!(!place(9.0, None, Some(Tried::Changing)).is_false());
    }

    #[test]
    fn the_kinds_with_stresses_of_solids_have_peaks() {
        let has: Vec<&str> = StudyKind::all_new()
            .filter(|k| k.has_peaks())
            .map(|k| k.about().base)
            .collect();
        for base in ["Static", "Nonlinear Static", "Wheel Vibration"] {
            assert!(has.contains(&base), "{base} is not in {has:?}");
        }
        for base in ["Natural Frequencies", "Buckling", "Thin Part"] {
            assert!(!has.contains(&base), "{base}");
        }
    }

    #[test]
    fn a_study_gives_the_value_away_as_a_number() {
        let mut a = Analysis::with_static_case();
        let study = &mut a.studies[0];
        assert_eq!(study.number(VON_MISES_AWAY), None);
        let values = Values::Static(StaticValues::default());
        let mut solution = Solution::new("0".into(), 1, 1, values);
        let away = |von_mises| AwayValue {
            body: None,
            von_mises,
            at: [0.0; 3],
            left_out: 1.0,
            settled: true,
        };
        solution.peaks = Some(StressPeaks {
            highest: vec![place(681.0, Some(FalseBy::InnerCorner(270.0)), None)],
            away: vec![away(300.0), away(310.0)],
        });
        study.solution = Some(solution);
        assert_eq!(study.number(VON_MISES_AWAY), Some(vec![310.0]));
    }
}
