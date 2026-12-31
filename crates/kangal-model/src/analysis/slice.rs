// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a study is computed on instead of the whole bodies: a slice of them
//! (docs/design/slices.md).

use super::graph::{Feed, TEMPERATURE};
use super::{Study, StudyKind};
use serde::{Deserialize, Serialize};

/// What the slice stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SliceWay {
    /// A thin plate: no stress across it.
    FlatStress,
    /// A long body between ends that do not give.
    FlatStrain,
    /// A long body whose ends stay flat, but move and tilt.
    FlatEnds,
    /// All the way round an axis.
    Round,
}

impl SliceWay {
    pub const ALL: [SliceWay; 4] = [
        SliceWay::FlatStress,
        SliceWay::FlatStrain,
        SliceWay::FlatEnds,
        SliceWay::Round,
    ];

    /// Can the length its loads are for be another than the drawn one?
    pub fn has_depth(self) -> bool {
        matches!(self, SliceWay::FlatStrain | SliceWay::FlatEnds)
    }

    pub fn is_round(self) -> bool {
        self == SliceWay::Round
    }
}

/// The slice a study is computed on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slice {
    pub way: SliceWay,
    /// Across the plane, of a round one along its axis; any length.
    pub toward: [f64; 3],
    /// Of a round one: a point of its axis, mm.
    #[serde(default, skip_serializing_if = "is_origin")]
    pub point: [f64; 3],
    /// Of a flat one: how far its plane lies from the middle of the bodies, mm.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub off_middle: f64,
    /// Of a long body: the length its loads are for, mm; absent: as drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_origin(p: &[f64; 3]) -> bool {
    *p == [0.0; 3]
}

impl Slice {
    /// Along the axis Z of the part.
    pub fn usual(way: SliceWay) -> Slice {
        Slice {
            way,
            toward: [0.0, 0.0, 1.0],
            point: [0.0; 3],
            off_middle: 0.0,
            depth: None,
        }
    }

    pub(super) fn is_usable(&self) -> bool {
        let finite = |v: &[f64; 3]| v.iter().all(|x| x.is_finite());
        finite(&self.toward)
            && self.toward.iter().any(|x| *x != 0.0)
            && finite(&self.point)
            && self.off_middle.is_finite()
            && self.depth.is_none_or(|d| d > 0.0 && d.is_finite())
    }

    /// Do both cut the bodies in the same place, so that one can take the
    /// temperatures of the other node by node?
    pub fn cuts_like(&self, other: &Slice) -> bool {
        self.way.is_round() == other.way.is_round()
            && self.toward == other.toward
            && match self.way.is_round() {
                true => self.point == other.point,
                false => self.off_middle == other.off_middle,
            }
    }

    /// As the stamp of a solution writes it.
    pub fn stamp(&self) -> String {
        let depth = self.depth.filter(|_| self.way.has_depth());
        let place = match self.way.is_round() {
            true => format!("{:?}", self.point),
            false => format!("{}", self.off_middle),
        };
        format!("slice {:?} {:?} {place} {depth:?}", self.way, self.toward)
    }
}

impl StudyKind {
    /// Can it be computed on a slice of the bodies?
    pub fn takes_slices(self) -> bool {
        matches!(
            self,
            StudyKind::Static | StudyKind::HeatSteady | StudyKind::HeatOverTime(_)
        )
    }
}

/// Can `into` take what `feed` carries from `from`, as far as their slices go?
/// A result of a slice stands on no volume mesh: only temperatures go on, to a
/// study on the same slice with the same mesh settings.
pub(super) fn slices_fit(feed: &Feed, from: &Study, into: &Study) -> bool {
    match (&from.slice, &into.slice) {
        (None, None) => true,
        (Some(a), Some(b)) => feed.what == TEMPERATURE && a.cuts_like(b) && from.mesh == into.mesh,
        // Temperatures and pushes alone, never the whole of another kind.
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Analysis;

    #[test]
    fn results_of_a_slice_go_to_the_same_slice_only() {
        let mut a = Analysis::with_static_case();
        let (held, mesh) = (a.studies[0].id, a.studies[0].mesh);
        let heat = a.add_study(StudyKind::HeatSteady, mesh, None);
        assert!(a.joins(heat, held).is_ok());
        let round = Slice::usual(SliceWay::Round);
        a.study_mut(heat).unwrap().slice = Some(round);
        assert_eq!(a.joins(heat, held).err(), Some("err_ana_slice_input"));
        a.study_mut(held).unwrap().slice = Some(Slice::usual(SliceWay::FlatStrain));
        assert_eq!(a.joins(heat, held).err(), Some("err_ana_slice_input"));
        a.study_mut(held).unwrap().slice = Some(round);
        a.join(heat, held, TEMPERATURE).unwrap();
        assert_eq!(a.links_hold(), Ok(()));
        let moved = Slice {
            point: [1.0, 0.0, 0.0],
            ..round
        };
        a.study_mut(held).unwrap().slice = Some(moved);
        assert_eq!(a.links_hold(), Err("err_ana_slice_input"));
    }

    #[test]
    fn a_slice_needs_a_direction_and_a_kind_that_takes_it() {
        let mut a = Analysis::with_static_case();
        let own = |a: &mut Analysis, s: Slice| {
            a.studies[0].slice = Some(s);
            a.studies[0].values_hold().is_ok()
        };
        let usual = Slice::usual(SliceWay::FlatStrain);
        assert!(own(&mut a, usual));
        assert!(!a.studies[0].needs_mesh() && a.studies[0].needs_bodies());
        let bad = [
            Slice {
                toward: [0.0; 3],
                ..usual
            },
            Slice {
                depth: Some(0.0),
                ..usual
            },
            Slice {
                off_middle: f64::NAN,
                ..usual
            },
        ];
        for s in bad {
            assert!(!own(&mut a, s), "{s:?}");
        }
        assert!(own(&mut a, usual));
        a.studies[0].refine = Some(crate::analysis::Refinement::USUAL);
        assert!(a.studies[0].values_hold().is_err());
        assert!(!StudyKind::Combined.takes_slices());
    }
}
